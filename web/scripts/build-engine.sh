#!/bin/sh
# Builds the Vector engine (bindings/wasm) to WebAssembly into public/engine, where the
# editor loads it from its own package. Needs wasm-pack.
set -eu
web="$(cd "$(dirname "$0")/.." && pwd)"
repo="$(cd "$web/.." && pwd)"
if toolchain="$(rustc --print sysroot 2>/dev/null)" && [ -d "$toolchain/lib" ]; then
  export DYLD_FALLBACK_LIBRARY_PATH="$toolchain/lib${DYLD_FALLBACK_LIBRARY_PATH:+:$DYLD_FALLBACK_LIBRARY_PATH}"
fi
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$repo/target}"
cd "$repo"
wasm-pack build bindings/wasm --target web --release --no-typescript --out-dir "$web/public/engine"
rm -f "$web/public/engine/.gitignore" "$web/public/engine/package.json"
# The engine has one font compiled in and knows what the others hold
# (crates/support/text/src/to_come.rs): the editor gives it the files a drawing's type needs, and
# shows a family in its own face in the font menu with some of them. The kit's own fonts come from
# the repository; the others from the kition-fonts checkout next to it, or KITION_FONTS_DIR (never
# committed here): Chinese, Korean, and the other families of the font menu. Each comes with its
# licence.
fonts="${KITION_FONTS_DIR:-$repo/../kition-fonts}/fonts"
rm -rf "$web/public/resources/fonts"
mkdir -p "$web/public/resources/fonts"
cp "$repo"/assets/fonts/*.ttf "$repo"/assets/fonts/OFL-*.txt "$web/public/resources/fonts/"
copy() { # <font file in the checkout> <licence file beside it> <licence name in the package>
  if [ -f "$fonts/$1" ]; then
    cp "$fonts/$1" "$web/public/resources/fonts/"
    cp "$fonts/${1%/*}/$2" "$web/public/resources/fonts/$3"
  else
    echo "warning: no $1 in the kition-fonts checkout at $fonts" >&2
  fi
}
copy droid-sans-fallback/DroidSansFallbackFull.ttf NOTICE DroidSansFallback-NOTICE.txt
copy droid-sans-fallback/DroidSansFallbackFull.ttf LICENSE DroidSansFallback-LICENSE.txt
copy nanum-gothic/NanumGothic-Regular.ttf OFL.txt NanumGothic-OFL.txt
copy lora/Lora-Variable.ttf OFL.txt Lora-OFL.txt
copy bricolage-grotesque/BricolageGrotesque-Variable.ttf OFL.txt BricolageGrotesque-OFL.txt
copy tinos/Tinos-Regular.ttf OFL.txt Tinos-OFL.txt
copy tinos/Tinos-Bold.ttf OFL.txt Tinos-OFL.txt
copy tinos/Tinos-Italic.ttf OFL.txt Tinos-OFL.txt
copy tinos/Tinos-BoldItalic.ttf OFL.txt Tinos-OFL.txt
copy cousine/Cousine-Regular.ttf OFL.txt Cousine-OFL.txt
copy cousine/Cousine-Bold.ttf OFL.txt Cousine-OFL.txt
copy cousine/Cousine-Italic.ttf OFL.txt Cousine-OFL.txt
copy cousine/Cousine-BoldItalic.ttf OFL.txt Cousine-OFL.txt
copy arimo/Arimo-Variable.ttf OFL.txt Arimo-OFL.txt
copy arimo/Arimo-Italic-Variable.ttf OFL.txt Arimo-OFL.txt
copy ma-shan-zheng/MaShanZheng-Regular.ttf OFL.txt MaShanZheng-OFL.txt
