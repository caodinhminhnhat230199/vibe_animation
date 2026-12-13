#!/usr/bin/env python3
"""prog.py PART N STATUS [NOTE] | prog.py log MSG | prog.py updated TEXT | prog.py kpi IDX VALUE  (edits the DATA block of the progress page given by $PROG)"""
import sys, re, json
import os
P = os.environ.get('PROG')
if not P:
    sys.exit('set PROG=docs/progress/<page>.html')
s = open(P).read()
a = sys.argv[1:]
if a[0] == 'log':
    s = s.replace('  log: [\n', '  log: [\n    { at: "12-09", m: %s },\n' % json.dumps(a[1], ensure_ascii=False), 1)
elif a[0] == 'updated':
    s = re.sub(r'updated: "[^"]*"', 'updated: %s' % json.dumps(a[1], ensure_ascii=False), s, count=1)
elif a[0] == 'kpi':
    i = int(a[1]); ks = list(re.finditer(r'\{ v: "[^"]*"', s))
    m = ks[i]; s = s[:m.start()] + '{ v: %s' % json.dumps(a[2], ensure_ascii=False) + s[m.end():]
else:
    part, n, st = a[0], a[1], a[2]
    seg_start = s.index('key: "%s"' % part); seg_end = s.find('key: "P2', seg_start + 5); seg_end = len(s) if seg_end < 0 else seg_end
    seg = s[seg_start:seg_end]
    def rep(m):
        line = re.sub(r's: "[a-z]+"', 's: "%s"' % st, m.group(0))
        if len(a) > 3:
            line = re.sub(r', note: "[^"]*"', '', line)
            line = line.replace(' }', ', note: %s }' % json.dumps(a[3], ensure_ascii=False), 1)
        return line
    seg2, k = re.subn(r'\{ n: %s, [^\n]*\}' % n, rep, seg)
    assert k == 1, 'task not found'
    s = s[:seg_start] + seg2 + s[seg_end:]
open(P, 'w').write(s)
