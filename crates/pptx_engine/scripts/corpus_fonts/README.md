# Fonts embedded in the generated corpus

`generate_corpus.py` embeds these in `embedded-fonts.pptx`. Each is the Google Fonts
release (`github.com/google/fonts`, `ofl/<family>/`) subset to printable ASCII:

```sh
pyftsubset <Family>-Regular.ttf --unicodes='U+0020-007E' --layout-features='kern,liga' \
  --no-hinting --desubroutinize --name-IDs='*' --output-file=<Family>-Regular.ttf
```

All three are under the SIL Open Font License 1.1 (`OFL-<Family>.txt`).
