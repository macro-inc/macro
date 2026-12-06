#!/usr/bin/env bash
# Regenerates crates/engines/pptx/pptx_engine/fonts from system font packages
# (fonts-crosextra-carlito, fonts-crosextra-caladea, fonts-liberation, fonts-dejavu-core),
# Gelasio (downloaded from its GitHub repository), and the Noto Arabic,
# Hebrew and Indic fonts (downloaded from notofonts.github.io).
# Requires fonttools (`pip install fonttools`) and curl.
set -euo pipefail
OUT="$(cd "$(dirname "$0")/../fonts" && pwd)"
UNI="U+0000-024F,U+0250-02FF,U+0300-036F,U+0370-03FF,U+0400-04FF,U+1E00-1EFF,U+2000-206F,U+2070-209F,U+20A0-20CF,U+2100-214F,U+2150-218F,U+2190-21FF,U+2200-22FF,U+2300-23FF,U+2460-24FF,U+2500-257F,U+2580-259F,U+25A0-25FF,U+2600-26FF,U+2700-27BF,U+2B00-2BFF,U+FB00-FB06,U+FFFD"
for f in /usr/share/fonts/truetype/crosextra/*.ttf \
  /usr/share/fonts/truetype/liberation/LiberationSans-*.ttf \
  /usr/share/fonts/truetype/liberation/LiberationSerif-*.ttf \
  /usr/share/fonts/truetype/liberation/LiberationMono-*.ttf \
  /usr/share/fonts/truetype/dejavu/DejaVuSans.ttf \
  /usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf; do
  pyftsubset "$f" --unicodes="$UNI" --layout-features='kern,liga,clig,locl,mark,mkmk,ccmp' \
    --no-hinting --desubroutinize --name-IDs='*' --name-languages='*' \
    --output-file="$OUT/$(basename "$f")"
done

# Gelasio (Georgia's metric-compatible stand-in), bundled only in native
# builds; browsers fetch it on demand.
GELASIO="https://raw.githubusercontent.com/SorkinType/Gelasio/4d7a1d2c662582095982a3851e50d7f1e034255b/fonts/ttf"
GTMP="$(mktemp -d)"
for w in Regular Bold Italic BoldItalic; do
  curl -sSfL -o "$GTMP/Gelasio-$w.ttf" "$GELASIO/Gelasio-$w.ttf"
  pyftsubset "$GTMP/Gelasio-$w.ttf" --unicodes="$UNI" --layout-features='kern,liga,clig,locl,mark,mkmk,ccmp' \
    --no-hinting --desubroutinize --name-IDs='*' --name-languages='*' \
    --output-file="$OUT/Gelasio-$w.ttf"
done
rm -rf "$GTMP"

# Arabic and Hebrew: their own letters (with the Arabic presentation forms and
# the layout features shaping uses); other text falls back to the faces above.
NOTO="https://raw.githubusercontent.com/notofonts/notofonts.github.io/main/fonts"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
for f in NotoNaskhArabic NotoSansArabic; do
  for w in Regular Bold; do
    curl -sSfL -o "$TMP/$f-$w.ttf" "$NOTO/$f/hinted/ttf/$f-$w.ttf"
    pyftsubset "$TMP/$f-$w.ttf" \
      --unicodes='U+0020-007E,U+00A0,U+00AB,U+00BB,U+0600-06FF,U+0750-077F,U+08A0-08FF,U+FB50-FDFF,U+FE70-FEFF,U+200C-200F,U+2010-2027,U+25CC' \
      --layout-features='ccmp,locl,isol,init,medi,fina,rlig,liga,calt,rtlm,kern,mark,mkmk,curs' \
      --no-hinting --desubroutinize --name-IDs='*' --output-file="$OUT/$f-$w.ttf"
  done
done
for f in NotoSansHebrew NotoSerifHebrew; do
  for w in Regular Bold; do
    curl -sSfL -o "$TMP/$f-$w.ttf" "$NOTO/$f/hinted/ttf/$f-$w.ttf"
    pyftsubset "$TMP/$f-$w.ttf" \
      --unicodes='U+0020-007E,U+00A0,U+0590-05FF,U+FB1D-FB4F,U+200C-200F,U+20AA,U+25CC' \
      --layout-features='ccmp,locl,calt,rtlm,kern,mark,mkmk' \
      --no-hinting --desubroutinize --name-IDs='*' --output-file="$OUT/$f-$w.ttf"
  done
done

# Indic scripts, bundled only in native builds (browsers fetch them on
# demand): each script's letters with basic Latin, dandas, joiners and the
# rupee sign, and every layout feature (Indic shaping uses most of them).
COMMON='U+0020-007E,U+00A0,U+0964-0965,U+200B-200D,U+20B9,U+25CC'
while read -r f range; do
  for w in Regular Bold; do
    curl -sSfL -o "$TMP/$f-$w.ttf" "$NOTO/$f/hinted/ttf/$f-$w.ttf"
    pyftsubset "$TMP/$f-$w.ttf" --unicodes="$COMMON,$range" --layout-features='*' \
      --no-hinting --desubroutinize --name-IDs='*' --output-file="$OUT/$f-$w.ttf"
  done
done <<'EOF'
NotoSansDevanagari U+0900-097F,U+A8E0-A8FF,U+1CD0-1CFF
NotoSansBengali U+0980-09FF
NotoSansGurmukhi U+0A00-0A7F
NotoSansGujarati U+0A80-0AFF
NotoSansOriya U+0B00-0B7F
NotoSansTamil U+0B80-0BFF
NotoSansTelugu U+0C00-0C7F
NotoSansKannada U+0C80-0CFF
NotoSansMalayalam U+0D00-0D7F
EOF
