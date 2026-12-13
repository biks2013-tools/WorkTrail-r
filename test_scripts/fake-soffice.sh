#!/bin/sh
# A stand-in for LibreOffice's soffice, for the side-by-side check (crates/worktrail/tests/parity.rs): it is
# asked `… --convert-to pdf --outdir <dir> <file>` and puts the sample PDF beside itself (sample.pdf) there, as
# the PDF of the file. A file named fail… fails with a message, one named nopdf… makes nothing. What it was
# asked is added to soffice.log beside it.
here=$(dirname "$0"); out=""; file=""
while [ $# -gt 0 ]; do
  case "$1" in
    --outdir) out="$2"; shift ;;
    *) file="$1" ;;
  esac
  shift
done
name=$(basename "$file")
echo "$name" >> "$here/soffice.log"
case "$name" in
  fail*) echo "  boom: cannot load $name  " >&2; exit 1 ;;
  nopdf*) exit 0 ;;
esac
cp "$here/sample.pdf" "$out/${name%.*}.pdf"
