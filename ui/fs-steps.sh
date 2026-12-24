# Each step of the try-out, built one after the other. Scratch.
set -e
cp fs-measure.mjs /tmp/; n=${1:-8}
git fetch -q --depth=$((n+2)) origin "$(git rev-parse HEAD)"
for c in $(echo ${STEPS:-$(git log --reverse --format=%h -n $n HEAD)}); do git checkout -q $c -- src vite.config.ts; git ls-files --deleted src >/dev/null; echo "STEP $(git log -1 --format=%s $c)"; git ls-files -z --others src | xargs -0 -r rm; node fs-measure.mjs $(git log -1 --format=%s $c | grep -oE 'E[0-9]+[a-z]?' | head -1 || true)${c} map; node fs-closure.mjs $c; done
node fs-measure.mjs alone alone
