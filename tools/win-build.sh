#!/bin/bash
# Windows build from Linux (the albion-win task on the build PC): release exe, tests under Wine, zip in dist/.
# Needs: rust with the x86_64-pc-windows-msvc target, cargo-xwin, clang, lld, llvm, flatpak org.winehq.Wine.
set -eo pipefail
export PATH="$HOME/.cargo/bin:$PATH"
T=x86_64-pc-windows-msvc
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$HOME/.cache/build/albion-gobbler}"
VER=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
cargo xwin build --release --locked --target $T
log=$(mktemp)
cargo xwin test --no-run --locked --target $T 2>&1 | tee "$log"
test_exe=$(sed -n 's/.*Executable .*(\(.*\.exe\))$/\1/p' "$log" | tail -1)
rm -f "$log"
[[ $test_exe = /* ]] || test_exe="$PWD/$test_exe"
echo "== tests under Wine"
dir=$(mktemp -d /var/tmp/albion-test.XXXXXX)
trap 'rm -rf "$dir"' EXIT
cp "$test_exe" "$dir/tests.exe"
chmod 755 "$dir" "$dir/tests.exe"
run=(timeout 900 flatpak run --filesystem="$dir":ro --env=WINEDEBUG=-all --command=wine org.winehq.Wine "$dir/tests.exe")
# the build agent is root: Flatpak then has to run as the owner of the home folder
if [[ $EUID = 0 ]]; then
  user=$(stat -c %U "$HOME")
  run=(runuser -u "$user" -- env HOME="$HOME" XDG_RUNTIME_DIR="/run/user/$(id -u "$user")" "${run[@]}")
fi
"${run[@]}"
mkdir -p dist
python3 -I -c 'import zipfile,sys; z=zipfile.ZipFile(sys.argv[2],"w",zipfile.ZIP_DEFLATED,compresslevel=9); z.write(sys.argv[1],"albion-gobbler.exe")' \
  "$CARGO_TARGET_DIR/$T/release/albion-gobbler.exe" "dist/albion-gobbler-$VER-windows-x64.zip"
sha256sum dist/albion-gobbler-$VER-windows-x64.zip
