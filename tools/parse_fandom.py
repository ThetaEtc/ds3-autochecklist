import json, re, sys
raw = json.load(open(sys.argv[1], encoding='utf-8'))
rows = [l.rstrip('\n').split('\t') for l in open(sys.argv[2], encoding='utf-8') if not l.startswith('#')]

def strip_templates(s):
    out, depth, i = [], 0, 0
    while i < len(s):
        if s.startswith('{{', i): depth += 1; i += 2; continue
        if s.startswith('}}', i) and depth: depth -= 1; i += 2; continue
        if depth == 0: out.append(s[i])
        i += 1
    return ''.join(out)

def plain(s):
    s = re.sub(r'<ref[^>]*/>|<ref[^>]*>.*?</ref>', '', s, flags=re.S)
    s = re.sub(r'<gallery.*?</gallery>', '', s, flags=re.S)
    s = strip_templates(s)
    s = re.sub(r'\[\[(?:File|Файл|Image|Category|Категория):[^\]]*\]\]', '', s)
    s = re.sub(r'\[\[[^\]|]*\|([^\]]*)\]\]', r'\1', s)
    s = re.sub(r'\[\[([^\]]*)\]\]', r'\1', s)
    s = re.sub(r'\[https?://\S+ ([^\]]*)\]', r'\1', s)
    s = re.sub(r"'''?", '', s)
    s = re.sub(r'<br\s*/?>', ' ', s)
    s = re.sub(r'<[^>]+>', '', s)
    s = s.replace('&nbsp;', ' ').replace('&ndash;', '–')
    return re.sub(r'[ \t]+', ' ', s).strip()

def section(text, names):
    m = re.search(r'^==\s*(' + '|'.join(names) + r')\s*==\s*$', text, re.M)
    if not m: return ''
    rest = text[m.end():]
    n = re.search(r'^==[^=].*?==\s*$', rest, re.M)
    return rest[:n.start()] if n else rest

def lines(sec):
    """Список пунктов: каждая строка-пункт и её подпункты склеены."""
    res = []
    for l in sec.split('\n'):
        t = plain(l.lstrip('*#:').strip())
        if not t: continue
        res.append(t)
    return res

def infobox_field(text, field):
    m = re.search(r'\|\s*' + field + r'\s*=\s*(.*?)\s*(?=\|\s*[\w ]+\s*=|\n?}})', text, re.S)
    return plain(m.group(1)) if m else ''

def split_versions_en(sec, base):
    """'''Name+1''' (NG+) -> пункты под ним."""
    parts = {}; cur = None
    for l in sec.split('\n'):
        m = re.match(r"^\*\s*'''(.+?)'''", l)
        if m and m.group(1).replace(' ', '').startswith(base.replace(' ', '')):
            cur = re.sub(r'\s+\+', '+', m.group(1).strip()); parts[cur] = []; continue
        if cur is None:
            cur = base; parts.setdefault(cur, [])
        t = plain(l.lstrip('*#:').strip())
        if t: parts[cur].append(t)
    return parts

def split_versions_ru(sec, base_ru):
    parts = {0: []}; cur = 0
    for l in sec.split('\n'):
        m = re.match(r"^\s*'*(.+?)\s*\+\s*(\d)'*\s*:\s*'*\s*$", l)
        if m:
            cur = int(m.group(2)); parts[cur] = []; continue
        t = plain(l.lstrip('*#:').strip())
        if not t: continue
        if l.lstrip().startswith('*'):
            v = re.search(r'\+\s?(\d)(?!\d)', t)
            lvl = int(v.group(1)) if v and not t.startswith('(') else (cur if cur else 0)
            parts.setdefault(lvl, []).append(t)
        else:
            parts.setdefault(cur, []).append(t)
    return parts

out = {}
for kind, key, name, tag, hint in rows:
    if kind not in ('rings', 'sorceries', 'pyromancies', 'miracles'): continue
    base = re.sub(r'\+\d$', '', name) if kind == 'rings' else name
    lvl = int(name[-1]) if kind == 'rings' and re.search(r'\+\d$', name) else 0
    en = raw['en'].get(base); ru = raw['ru'].get(en['ru']) if en and en['ru'] else None
    e = {}
    if en:
        e['page_en'] = en['title']
        sec = section(en['text'], ['Availability', 'Location', 'Locations', 'Acquisition'])
        if kind == 'rings':
            v = split_versions_en(sec, base)
            e['loc_en'] = v.get(name) or (v.get(base) if lvl == 0 else []) or []
            tabs = re.split(r'\|-\|', en['text'])
            for t in tabs:
                if re.search(r'\|\s*name\s*=\s*' + re.escape(name) + r'\s*\n', t):
                    e['eff_en'] = infobox_field(t, 'effect')
        else:
            e['loc_en'] = lines(sec)
            eff = section(en['text'], ['Effect'])
            if eff:
                first = lines(eff)
                if first: e['eff_en'] = re.split(r'(?<=\.)\s', first[0])[0]
    if ru:
        e['page_ru'] = en['ru']
        e['name_ru'] = infobox_field(ru['text'], 'Название') or re.sub(r' \(Dark Souls III\)$', '', en['ru'])
        if lvl: e['name_ru'] += f' +{lvl}'
        sec = section(ru['text'], ['Местонахождение', 'Местонахождения', 'Расположение', 'Где найти', 'Получение', 'Как получить'])
        if kind == 'rings':
            e['loc_ru'] = split_versions_ru(sec, e['name_ru']).get(lvl, [])
            e['eff_ru'] = infobox_field(ru['text'], 'Эффект')
        else:
            e['loc_ru'] = lines(sec)
    out[f'{kind}|{name}'] = {k: v for k, v in e.items() if v}
doc = {
  '_license': 'Location texts, effects and Russian names in this file come from the Dark Souls Wiki on Fandom '
              '(https://darksouls.fandom.com and https://darksouls.fandom.com/ru), by its contributors, '
              'licensed CC BY-SA 3.0 (https://creativecommons.org/licenses/by-sa/3.0/). '
              'This file is distributed under the same license. Text was converted from wiki markup to plain text.',
  'items': out,
}
json.dump(doc, open(sys.argv[3], 'w', encoding='utf-8'), ensure_ascii=False, separators=(',', ':'))
for k in ('loc_en', 'loc_ru', 'eff_en', 'eff_ru', 'name_ru'):
    miss = [n for n, v in out.items() if k not in v]
    print(k, 'missing', len(miss), miss[:12])
