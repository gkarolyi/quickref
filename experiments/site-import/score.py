"""Score the probe's JSON lines. Only the fixed, simple fixture URLs are expected."""
import json
import re
import sys
from collections import Counter
from pathlib import Path
from urllib.parse import unquote


def urls(value):
    if isinstance(value, list):
        for item in value:
            yield from urls(item)
    elif isinstance(value, dict):
        if value.get('annotation_type') == 'link':
            yield value['url']
        for item in value.values():
            yield from urls(item)


pages = {p['name']: p for p in map(json.loads, sys.stdin)}
assert len(pages) == 7
stats = Counter()
native, tree, headings = {}, {}, {}
links = []
for name, page in pages.items():
    blocks = page['blocks']
    nodes = page['tree']['nodes']
    stats['html bytes'] += len(page['html'].encode())
    stats['tree bytes'] += page['tree_bytes']
    code = [text for tag, text, _, _ in blocks if tag == 'pre']
    converted = [n['content'] for n in nodes if n['content']['node_type'] == 'code']
    assert code == [n['text'] for n in converted]
    stats['identical code blocks'] += len(code)
    stats['native languages'] += sum(bool(b[2]) for b in blocks)
    stats['tree languages'] += sum(bool(c.get('language')) for c in converted)
    hrefs = re.findall(r'href="([^"]+)"', ''.join(b[3] for b in blocks))
    assert hrefs == list(urls(nodes))
    for href in hrefs:
        path, fragment = href.split('#')
        links.append((path or name, fragment))
    for fragment, i in page['anchors'].items():
        if fragment:
            native[name, fragment] = blocks[i][1]
    for node in nodes:
        attrs = node.get('attributes', {})
        fragment = attrs.get('id') or attrs.get('name')
        if fragment:
            tree[name, fragment] = node['content']['text']
    for tag, text, _, html in blocks:
        if re.fullmatch('h[1-6]', tag) and (match := re.match(r'<h. id="([^"]+)"', html)):
            headings[name, match[1]] = text

assert tree == headings
assert all(native[key] == text for key, text in tree.items())
print(dict(stats))
for label, targets in [('native', native), ('tree', tree)]:
    print(label, len(targets), 'anchors;', sum(k in targets for k in links), '/', len(links), 'links mapped')
print('native only:', sorted(native.keys() - tree.keys()))
fixtures = Path(__file__).resolve().parents[2] / 'fixtures'
for pack in ['rust', 'orbit', 'fidelity']:
    symbols = json.loads((fixtures / f'{pack}.quickref/symbols.json').read_text())
    expected = {}
    for symbol in symbols:
        path, fragment = unquote(symbol['target']).split('#')
        path = path.replace('rotation guide.html', 'rotation.html')
        if path in pages:
            expected[path, fragment] = symbol['name']
    print(pack, 'exact heading names at original target:',
          sum(headings.get(k) == v for k, v in expected.items()), '/', len(expected))
