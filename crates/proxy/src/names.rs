//! Names, rules and addresses. Everything that decides where a connection may go.

use crate::{Why, problem};
use protocol::Problem;
use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};

/// Always in one form: small letters, no dot at the end.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Host {
    Name(String),
    Ip(IpAddr),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Target {
    pub host: Host,
    pub port: u16,
}

/// Names that only mean something on this computer or this network.
const LOCAL: [&str; 5] = ["localhost", "local", "internal", "lan", "home.arpa"];

impl Host {
    /// Reads a name strictly. What two programs could read in two ways is refused, not repaired.
    pub fn parse(text: &str) -> Result<Host, Why> {
        if let Some(v6) = text.strip_prefix('[') {
            let v6 = v6.strip_suffix(']').ok_or(Why::Broken)?;
            return v6
                .parse()
                .map(|ip| Host::Ip(IpAddr::V6(ip)))
                .map_err(|_| Why::Broken);
        }
        let name = text.strip_suffix('.').unwrap_or(text).to_ascii_lowercase();
        let label = |l: &str| {
            (1..=63).contains(&l.len())
                && l.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        };
        if name.len() > 253 || !name.split('.').all(label) {
            return Err(Why::Broken);
        }
        // Browsers and Windows read `2130706433`, `0x7f.1` and `0177.0.0.1` as an address. Only the normal form is one here.
        let last = name.rsplit('.').next().unwrap_or("");
        if last.starts_with("0x") || last.bytes().all(|b| b.is_ascii_digit()) {
            return name
                .parse()
                .map(|ip| Host::Ip(IpAddr::V4(ip)))
                .map_err(|_| Why::Broken);
        }
        // Windows tries a name of one word on the local network.
        if !name.contains('.') || LOCAL.iter().any(|l| at_or_below(&name, l)) {
            return Err(Why::Local);
        }
        Ok(Host::Name(name))
    }
}

/// Endings under which anyone can get a name. Only the common ones: the whole list has thousands and changes often.
const SHARED: &str = "appspot.com azureedge.net azurewebsites.net blogspot.com cloudfront.net deno.dev duckdns.org \
    firebaseapp.com fly.dev github.io gitlab.io glitch.me herokuapp.com hf.space loca.lt lovable.app me.uk \
    myshopify.com netlify.app ngrok-free.app ngrok.app ngrok.io nip.io onrender.com pages.dev r2.dev replit.app \
    run.app sslip.io supabase.co surge.sh trycloudflare.com vercel.app web.app wordpress.com workers.dev";
/// The same, with regions and kinds of service in between.
const CLOUDS: [&str; 4] = [
    "amazonaws.com",
    "cloudapp.azure.com",
    "core.windows.net",
    "digitaloceanspaces.com",
];

fn at_or_below(name: &str, top: &str) -> bool {
    let rest = name.strip_suffix(top);
    rest.is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
}

/// `co.uk`, `com.au` and so on are seen by their form.
fn shared(name: &str) -> bool {
    const KINDS: [&str; 10] = [
        "ac", "co", "com", "edu", "go", "gov", "ne", "net", "or", "org",
    ];
    let country = |(kind, land): (&str, &str)| KINDS.contains(&kind) && land.len() == 2;
    !name.contains('.')
        || name.split_once('.').is_some_and(country)
        || SHARED.split(' ').any(|top| top == name)
        || CLOUDS.iter().any(|top| at_or_below(name, top))
}

impl Host {
    /// The part someone registered: `evil.nl` of `github.com.evil.nl`.
    pub fn site(&self) -> String {
        let Host::Name(name) = self else {
            return self.to_string();
        };
        let mut site = name.as_str();
        while let Some((_, above)) = site.split_once('.') {
            if shared(above) {
                break;
            }
            site = above;
        }
        site.to_owned()
    }
}

impl fmt::Display for Host {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Host::Name(n) => f.write_str(n),
            Host::Ip(IpAddr::V4(ip)) => ip.fmt(f),
            Host::Ip(IpAddr::V6(ip)) => write!(f, "[{ip}]"),
        }
    }
}

impl fmt::Display for Target {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}:{}", self.host, self.port)
    }
}

/// `name`, `name:443` or `[::1]:443`.
pub(crate) fn split_port(text: &str) -> Result<(&str, Option<u16>), Why> {
    let at = match text.rfind(':') {
        Some(at) if !text.ends_with(']') => at,
        _ => return Ok((text, None)),
    };
    let port = &text[at + 1..];
    // `parse` alone also takes "+443" and "00443".
    if port.starts_with('0') || !port.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Why::Broken);
    }
    let port = port.parse().map_err(|_| Why::Broken)?;
    Ok((&text[..at], Some(port)))
}

impl Target {
    pub fn parse(text: &str, port: Option<u16>) -> Result<Target, Why> {
        let (host, own) = split_port(text)?;
        Ok(Target {
            host: Host::parse(host)?,
            port: own.or(port).ok_or(Why::Broken)?,
        })
    }
}

/// One line of the list of allowed names:
///
/// - `example.com` is that name only, on ports 80 and 443
/// - `*.example.com` is every name below it, but not `example.com` itself
/// - `example.com:8443` is that port only
///
/// A wide rule for an ending that anyone can get a name under, such as `*.co.uk` or `*.github.io`, is refused. That's
/// checked with a short list of the common ones and **isn't complete**, so show the user what a wide rule allows.
///
/// `Display` gives the same text back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    host: Host,
    pub(crate) below: bool,
    port: Option<u16>,
}

impl Rule {
    pub fn parse(text: &str) -> Result<Rule, Problem> {
        let bad = |why: &str| problem(&format!("\"{text}\" can't be allowed: {why}."), None);
        if !text.is_ascii() {
            return Err(bad(
                "write a name with other letters in its xn-- form, so it can't be mistaken for another one",
            ));
        }
        let (name, below) = match text.strip_prefix("*.") {
            Some(rest) => (rest, true),
            None => (text, false),
        };
        let read = split_port(name).and_then(|(name, port)| Ok((Host::parse(name)?, port)));
        let (host, port) = match read {
            Ok(x) => x,
            Err(Why::Local) if below && !name.contains('.') => {
                return Err(bad("it would allow far too many sites"));
            }
            Err(Why::Local) => return Err(bad("it is a name on your own computer or network")),
            Err(_) => {
                return Err(bad(
                    "write only a name, such as example.com or *.example.com",
                ));
            }
        };
        match host {
            Host::Ip(_) if below => Err(bad("a number has nothing below it")),
            Host::Ip(ip) if !public(ip) => {
                Err(bad("it is an address on your own computer or network"))
            }
            Host::Name(name) if below && shared(&name) => {
                Err(bad("anyone can get a name with that ending"))
            }
            host => Ok(Rule { host, below, port }),
        }
    }

    pub(crate) fn fits(&self, t: &Target) -> bool {
        let port = match self.port {
            Some(p) => p == t.port,
            None => t.port == 80 || t.port == 443,
        };
        let host = match (&self.host, &t.host) {
            (Host::Name(rule), Host::Name(name)) if self.below => name
                .strip_suffix(rule.as_str())
                .is_some_and(|rest| rest.ends_with('.')),
            (rule, host) => rule == host,
        };
        port && host
    }
}

impl fmt::Display for Rule {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let star = if self.below { "*." } else { "" };
        write!(f, "{star}{}", self.host)?;
        self.port.map_or(Ok(()), |p| write!(f, ":{p}"))
    }
}

/// An address on the open internet. A list of what is good where that's possible: new special addresses are then
/// refused by themselves.
pub(crate) fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => public4(ip),
        IpAddr::V6(ip) => public6(ip),
    }
}

fn public4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    !matches!(
        (a, b, c),
        (0 | 10 | 127 | 224.., _, _)
            | (100, 64..=127, _) // between a provider and its customers, also Tailscale
            | (169, 254, _) // link local, also the secrets of cloud computers
            | (172, 16..=31, _)
            | (192, 0, 0 | 2)
            | (192, 88, 99)
            | (192, 168, _)
            | (198, 18 | 19, _)
            | (198, 51, 100)
            | (203, 0, 113)
    ) && ip != Ipv4Addr::new(168, 63, 129, 16) // Azure's own service inside its computers
}

fn public6(ip: Ipv6Addr) -> bool {
    let s = ip.segments();
    // Networks without IPv4 write every IPv4 address like this. What counts is the address inside.
    if s[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
        let [.., a, b, c, d] = ip.octets();
        return public4(Ipv4Addr::new(a, b, c, d));
    }
    // Only 2000::/3 is the internet. Outside it are ::1, ::ffff:127.0.0.1, fc00::/7, fe80::/10 and ff00::/8.
    s[0] & 0xe000 == 0x2000
        && !(s[0] == 0x2001 && s[1] < 0x200) // Teredo and other special ones
        && !(s[0] == 0x2001 && s[1] == 0xdb8)
        && s[0] != 0x2002 // 6to4: hides an IPv4 address
        && s[0] != 0x3fff
}

/// With IPv6, this computer and the others at home have public addresses too. Asks Windows from which address it
/// would go there. Nothing is sent. No answer counts as nearby: what can't be checked isn't connected to.
pub(crate) fn nearby(to: SocketAddr) -> bool {
    let any: IpAddr = match to {
        SocketAddr::V4(_) => Ipv4Addr::UNSPECIFIED.into(),
        SocketAddr::V6(_) => Ipv6Addr::UNSPECIFIED.into(),
    };
    let from = UdpSocket::bind((any, 0)).and_then(|s| {
        s.connect(to)?;
        s.local_addr()
    });
    near(from, to.ip())
}

fn near(from: std::io::Result<SocketAddr>, to: IpAddr) -> bool {
    match (from.map(|a| a.ip()), to) {
        (Ok(IpAddr::V6(a)), IpAddr::V6(b)) => a.segments()[..4] == b.segments()[..4],
        (Ok(from), _) => from == to,
        (Err(_), _) => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(s: &str) -> Result<Host, Why> {
        Host::parse(s)
    }

    #[test]
    fn capitals_and_a_dot_at_the_end_are_the_same_name() {
        let plain = Ok(Host::Name("example.com".into()));
        assert_eq!(name("example.com"), plain);
        assert_eq!(name("EXAMPLE.Com."), plain);
        for bad in [
            "example.com..",
            ".example.com",
            "a..b",
            "",
            ".",
            "a b.com",
            "a%2ecom.nl",
            "a@b.com",
            "a\\b.com",
        ] {
            assert_eq!(name(bad), Err(Why::Broken), "{bad}");
        }
        assert_eq!(name(&format!("{}.com", "a".repeat(64))), Err(Why::Broken));
        assert_eq!(
            name(&format!("{}com", "abcdefg.".repeat(32))),
            Err(Why::Broken)
        );
    }

    #[test]
    fn other_alphabets_never_look_like_an_allowed_name() {
        // A Cyrillic a, wide letters, a wide dot, an invisible character, and a Kelvin sign that becomes a k.
        for bad in [
            "ex\u{430}mple.com",
            "ｅxample.com",
            "example。com",
            "exam\u{200b}ple.com",
            "\u{212a}.com",
            "①②⑦.0.0.1",
        ] {
            assert_eq!(name(bad), Err(Why::Broken), "{bad}");
            assert!(Rule::parse(bad).is_err(), "{bad}");
        }
        let rule = Rule::parse("example.com").unwrap();
        assert!(!rule.fits(&Target::parse("xn--exmple-4nf.com:443", None).unwrap()));
    }

    #[test]
    fn numbers_written_in_odd_ways_are_refused() {
        for bad in [
            "2130706433",
            "0x7f000001",
            "0x7f.1",
            "127.1",
            "127.0.1",
            "0177.0.0.1",
            "127.0.0.01",
            "127.0.0.0x1",
            "127.0.0.1.1",
            "256.1.1.1",
            "1.2.3.4..",
            "0x",
            "[::1",
            "[fe80::1%25eth0]",
            "[::1]x",
            "[127.0.0.1]",
        ] {
            assert_eq!(name(bad), Err(Why::Broken), "{bad}");
        }
        assert_eq!(name("127.0.0.1"), Ok(Host::Ip(Ipv4Addr::LOCALHOST.into())));
        assert_eq!(
            name("[0:0:0:0:0:0:0:1]"),
            Ok(Host::Ip(Ipv6Addr::LOCALHOST.into()))
        );
    }

    #[test]
    fn names_of_the_own_network_are_refused() {
        for bad in [
            "localhost",
            "LOCALHOST.",
            "a.localhost",
            "router",
            "printer.local",
            "metadata.google.internal",
            "nas.home.arpa",
        ] {
            assert_eq!(name(bad), Err(Why::Local), "{bad}");
        }
    }

    #[test]
    fn ports() {
        assert_eq!(Target::parse("a.nl:8443", None).unwrap().port, 8443);
        assert_eq!(Target::parse("a.nl", Some(80)).unwrap().port, 80);
        for bad in [
            "a.nl",
            "a.nl:",
            "a.nl:0",
            "a.nl:+443",
            "a.nl:0443",
            "a.nl:65536",
            "a.nl: 443",
            "a.nl:443:443",
            "::1:443",
        ] {
            assert!(Target::parse(bad, None).is_err(), "{bad}");
        }
    }

    #[test]
    fn rules() {
        let fits = |rule: &str, target: &str| {
            Rule::parse(rule)
                .unwrap()
                .fits(&Target::parse(target, None).unwrap())
        };
        assert!(fits("Example.com", "example.com:443"));
        assert!(fits("example.com", "example.com:80"));
        assert!(!fits("example.com", "example.com:22"));
        assert!(!fits("example.com", "a.example.com:443"));
        assert!(!fits("example.com", "example.com.evil.nl:443"));
        assert!(!fits("example.com", "evilexample.com:443"));
        assert!(fits("*.example.com", "a.b.example.com:443"));
        assert!(!fits("*.example.com", "example.com:443"));
        assert!(!fits("*.example.com", "evilexample.com:443"));
        assert!(fits("example.com:22", "example.com:22"));
        assert!(!fits("example.com:22", "example.com:443"));
        assert!(fits("1.1.1.1", "1.1.1.1:443"));
        assert!(fits("[2606:4700::1111]:53", "[2606:4700:0::1111]:53"));
        for bad in [
            "*",
            "*.com",
            "a.*.com",
            "*.*.com",
            "https://a.nl",
            "a.nl/x",
            "localhost",
            "127.0.0.1",
            "10.0.0.1:80",
            "*.1.1.1.1",
            "",
            " a.nl",
        ] {
            assert!(Rule::parse(bad).is_err(), "{bad}");
        }
        for good in ["a.nl", "*.a.nl:8443", "[2606:4700::1111]:53", "1.1.1.1"] {
            assert_eq!(Rule::parse(good).unwrap().to_string(), good);
        }
    }

    #[test]
    fn only_the_open_internet_is_public() {
        for ip in [
            "0.0.0.0",
            "10.1.2.3",
            "100.64.0.1",
            "100.100.100.200",
            "127.0.0.1",
            "127.255.0.9",
            "169.254.169.254",
            "172.16.0.1",
            "172.31.9.9",
            "192.0.0.1",
            "192.0.2.1",
            "192.168.1.1",
            "198.18.0.1",
            "203.0.113.5",
            "224.0.0.251",
            "239.1.1.1",
            "255.255.255.255",
            "168.63.129.16",
            "::",
            "::1",
            "::127.0.0.1",
            "::ffff:127.0.0.1",
            "::ffff:8.8.8.8",
            "::ffff:0:10.0.0.1",
            "64:ff9b::7f00:1",
            "64:ff9b::10.0.0.1",
            "64:ff9b:1::8.8.8.8",
            "100::1",
            "2001::1",
            "2001:db8::1",
            "2002:7f00:1::",
            "2002:c0a8:101::1",
            "3fff::1",
            "fc00::1",
            "fd00:ec2::254",
            "fe80::1",
            "fec0::1",
            "ff02::1",
        ] {
            assert!(!public(ip.parse().unwrap()), "{ip}");
        }
        for ip in [
            "1.1.1.1",
            "100.63.0.1",
            "172.32.0.1",
            "192.0.1.1",
            "223.255.255.1",
            "64:ff9b::8.8.8.8",
            "2606:4700::1111",
            "2001:4860:4860::8888",
            "2a00:1450::1",
        ] {
            assert!(public(ip.parse().unwrap()), "{ip}");
        }
    }

    #[test]
    fn this_computer_and_its_neighbours_with_a_public_address() {
        let same = |a: &str, b: &str| {
            near(
                Ok((a.parse::<IpAddr>().unwrap(), 9).into()),
                b.parse().unwrap(),
            )
        };
        assert!(same("82.1.2.3", "82.1.2.3"));
        assert!(!same("192.168.1.5", "82.1.2.3"));
        assert!(same("2a02:a1:b:c::5", "2a02:a1:b:c:9::1"));
        assert!(!same("2a02:a1:b:c::5", "2a02:a1:b:d::5"));
        // What can't be checked counts as nearby.
        let no = std::io::ErrorKind::NetworkUnreachable.into();
        assert!(near(Err(no), "82.1.2.3".parse().unwrap()));
        // The real question to the system, for the only address every computer has.
        assert!(nearby("127.0.0.1:9".parse().unwrap()));
    }
}
