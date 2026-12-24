# bash test/walk4/all.sh <script:width:theme[:part]> ... in ui, with the demo built. Pictures and words come in out/.
mkdir -p ../out; for x in "$@"; do echo "=== $x"; timeout 1500 node test/walk4/${x%%:*}.mjs $(echo "$x" | cut -s -d: -f2- | tr : ' ') 2>&1 | tee "../out/${x//:/-}.txt" | grep -E '^(TWICE|# |  |PROBLEM|ERRORS|.*NOTHING HAPPENED)' ; done; exit 0
