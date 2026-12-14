import json, re, sys, time, urllib.parse, urllib.request
UA = {'User-Agent': 'Mozilla/5.0 (compatible; ds3-checklist-data/0.1)'}
OUT = sys.argv[2]
def api(base, **params):
    params.update(format='json', formatversion='2')
    url = base + '?' + urllib.parse.urlencode(params)
    for attempt in range(3):
        try:
            with urllib.request.urlopen(urllib.request.Request(url, headers=UA), timeout=30) as r:
                return json.load(r)
        except Exception as e:
            time.sleep(2); last = e
    raise last
def fetch(base, titles, lang=None):
    """title -> {'title', 'text', 'ru'}"""
    res = {}
    for i in range(0, len(titles), 50):
        chunk = titles[i:i+50]
        p = dict(action='query', prop='revisions|langlinks', rvprop='content', rvslots='main', titles='|'.join(chunk), redirects=1, lllimit='max')
        if lang: p['lllang'] = lang
        d = api(base, **p)['query']
        norm = {n['from']: n['to'] for n in d.get('normalized', [])}
        redir = {n['from']: n['to'] for n in d.get('redirects', [])}
        pages = {pg['title']: pg for pg in d['pages']}
        for t in chunk:
            t2 = norm.get(t, t); t2 = redir.get(t2, t2)
            pg = pages.get(t2)
            if not pg or pg.get('missing'): continue
            text = pg['revisions'][0]['slots']['main']['content']
            ru = next((l['title'] for l in pg.get('langlinks', []) if l['lang'] == 'ru'), None)
            res[t] = {'title': t2, 'text': text, 'ru': ru}
        time.sleep(1)
    return res
EN = 'https://darksouls.fandom.com/api.php'
RU = 'https://darksouls.fandom.com/ru/api.php'
rows = [l.rstrip('\n').split('\t') for l in open(sys.argv[1], encoding='utf-8') if not l.startswith('#')]
names = []
for kind, key, name, tag, hint in rows:
    if kind in ('rings',): name = re.sub(r'\+\d$', '', name)
    if kind in ('rings', 'sorceries', 'pyromancies', 'miracles') and name not in names: names.append(name)
cands = [n + ' (Dark Souls III)' for n in names]
got = fetch(EN, cands, 'ru')
missing = [n for n in names if n + ' (Dark Souls III)' not in got or got[n + ' (Dark Souls III)']['text'].lstrip().startswith('{{Disambig')]
got2 = fetch(EN, missing, 'ru')
en = {}
for n in names:
    g = got.get(n + ' (Dark Souls III)')
    if not g or g['text'].lstrip().startswith('{{Disambig'): g = got2.get(n)
    if g and 'Dark Souls III' in g['text']: en[n] = g
print('en found', len(en), 'of', len(names), 'missing:', [n for n in names if n not in en])
ru_titles = sorted({g['ru'] for g in en.values() if g['ru']})
ru = fetch(RU, ru_titles)
print('ru found', len(ru), 'of', len(ru_titles))
json.dump({'en': en, 'ru': ru}, open(OUT, 'w', encoding='utf-8'), ensure_ascii=False)
