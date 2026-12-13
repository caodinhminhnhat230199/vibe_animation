#!/bin/sh
# usage: scripts/sdd/mkdiff.sh <task-dir> <base> <head>  -> writes <task-dir>/review-<base>..<head>.diff for the reviewer
d=$1; b=$2; h=$3; f="$d/review-$b..$h.diff"
{ git log --oneline "$b..$h"; echo; git diff --stat "$b..$h"; echo; git diff -U8 "$b..$h"; } > "$f"
echo "$f $(wc -l < "$f") lines"
