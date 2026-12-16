//! What the proxy costs, next to the same thing without it:
//! `cargo test -j 4 --release -p proxy -- --ignored --nocapture`

use super::*;

const MB: usize = 1024 * 1024;
const SIZE: usize = 100 * MB;

/// Reads the first message, then: a size in it gives that many bytes, anything else comes back.
async fn bulk() -> Fake {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = listener.accept().await {
            s.set_nodelay(true).unwrap();
            tokio::spawn(async move {
                let mut buf = vec![0; 2048];
                let piece = vec![7; 64 * 1024];
                while let Ok(n @ 1..) = s.read(&mut buf).await {
                    if !buf[..n].ends_with(b"GIVE") {
                        let _ = s.write_all(&buf[..n]).await;
                        continue;
                    }
                    for _ in 0..SIZE / piece.len() {
                        let _ = s.write_all(&piece).await;
                    }
                }
            });
        }
    });
    Fake {
        port,
        got: Arc::default(),
    }
}

async fn download(s: &mut TcpStream) -> f64 {
    let begin = Instant::now();
    s.write_all(b"GIVE").await.unwrap();
    let (mut left, mut buf) = (SIZE, vec![0; 64 * 1024]);
    while left > 0 {
        left -= s.read(&mut buf).await.unwrap();
    }
    SIZE as f64 / MB as f64 / begin.elapsed().as_secs_f64()
}

/// One byte there and back, in microseconds.
async fn trip(s: &mut TcpStream) -> f64 {
    let begin = Instant::now();
    for _ in 0..200 {
        s.write_all(b"x").await.unwrap();
        s.read_exact(&mut [0]).await.unwrap();
    }
    begin.elapsed().as_secs_f64() * 1e6 / 200.0
}

fn middle(mut all: Vec<f64>) -> f64 {
    all.sort_by(f64::total_cmp);
    all[all.len() / 2]
}

#[cfg(windows)]
fn memory() -> usize {
    use windows_sys::Win32::System::ProcessStatus::*;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut m = PROCESS_MEMORY_COUNTERS::default();
    // SAFETY: the size that goes along is the size of the struct.
    unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut m, size_of_val(&m) as u32) };
    m.PagefileUsage
}
#[cfg(not(windows))]
fn memory() -> usize {
    0
}

async fn hello(s: &mut TcpStream) {
    s.set_nodelay(true).unwrap();
    let mut hello = client_hello(&["shop.nl"], 9999);
    s.write_all(&hello).await.unwrap();
    s.read_exact(&mut hello).await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "measures"]
async fn what_it_costs() {
    let server = bulk().await;
    let direct = || async {
        TcpStream::connect(("127.0.0.1", server.port))
            .await
            .unwrap()
    };

    let zero = memory();
    let mut idle = Vec::new();
    for _ in 0..20 {
        idle.push(start(&["shop.nl"]).await);
    }
    let one = (memory() - zero) as f64 / 20.0 / 1024.0;
    println!("a proxy without connections: {one:.1} KB");
    drop(idle);

    // Without the events being read, 256 of them fit.
    let mut t = start(&["shop.nl"]).await;
    t.at("shop.nl", &server);
    let mut events = std::mem::replace(&mut t.events, mpsc::channel(1).1);
    tokio::spawn(async move { while events.recv().await.is_some() {} });

    let mut all: [Vec<f64>; 6] = Default::default();
    for _ in 0..9 {
        let begin = Instant::now();
        let mut s = direct().await;
        hello(&mut s).await;
        all[0].push(begin.elapsed().as_secs_f64() * 1e6);
        all[2].push(trip(&mut s).await);
        all[4].push(download(&mut s).await);

        let begin = Instant::now();
        let mut s = t.connect("shop.nl:443").await.unwrap();
        hello(&mut s).await;
        all[1].push(begin.elapsed().as_secs_f64() * 1e6);
        all[3].push(trip(&mut s).await);
        all[5].push(download(&mut s).await);
    }
    let all = all.map(middle);
    println!(
        "a new connection:  {:.0} us direct, {:.0} us through it",
        all[0], all[1]
    );
    println!(
        "one byte and back: {:.0} us direct, {:.0} us through it",
        all[2], all[3]
    );
    println!(
        "100 MB:            {:.0} MB/s direct, {:.0} MB/s through it",
        all[4], all[5]
    );

    // The clients and the server are in this process too, so first without the proxy.
    let before = memory();
    let mut open = Vec::new();
    for _ in 0..200 {
        let mut s = direct().await;
        hello(&mut s).await;
        open.push(s);
    }
    sleep(Duration::from_millis(500)).await;
    let without = memory() - before;
    let before = memory();
    for _ in 0..200 {
        let mut s = t.connect("shop.nl:443").await.unwrap();
        hello(&mut s).await;
        open.push(s);
    }
    sleep(Duration::from_millis(500)).await;
    let with = memory() - before;
    let mb = |n: usize| n as f64 / MB as f64;
    println!(
        "200 quiet connections: {:.2} MB direct, {:.2} MB through it",
        mb(without),
        mb(with)
    );
}
