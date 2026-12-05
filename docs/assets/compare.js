(() => {
  'use strict';
  const byId = id => document.getElementById(id);
  const groups = [
    ['changed', '默认值变化'], ['added', '仅目标清单有'],
    ['removed', '仅源清单有'], ['unknown', '默认值待核实']
  ];
  // Resolve each note through its cataloged sources, never by release nickname.
  const notesByName = new Map();
  for (const note of upgradeCatalog.notes) {
    const entries = notesByName.get(note.name) || [];
    for (const source of upgradeCatalog.sources.filter(s => s.reference === note.reference)) {
      entries.push({ ...source, description: note.description });
    }
    notesByName.set(note.name, entries);
  }
  const builds = upgradeCatalog.builds;
  const url = new URL(location.href);
  const from = byId('from');
  const to = byId('to');
  const query = byId('query');
  let selected = url.searchParams.get('group');
  if (!groups.some(([key]) => key === selected)) selected = 'changed';
  query.value = url.searchParams.get('q') || '';
  let rows = [];
  let previousPair = {};
  const buttons = new Map();

  function element(tag, text) {
    const node = document.createElement(tag);
    if (text !== undefined) node.textContent = text;
    return node;
  }

  function descriptions(build, name) {
    return (notesByName.get(name) || []).filter(n => n.version === '*' || n.version === build.version);
  }

  function classify(oldValue, newValue) {
    if (oldValue === undefined && newValue === undefined) return 'missing';
    if (oldValue === undefined) return 'added';
    if (newValue === undefined) return 'removed';
    if (oldValue === null || newValue === null) return 'unknown';
    return oldValue === newValue ? 'same' : 'changed';
  }

  function valueOf(build, name) {
    return Object.hasOwn(build.defaults, name) ? build.defaults[name] : undefined;
  }

  function compare(before, after) {
    const names = new Set([...Object.keys(before.defaults), ...Object.keys(after.defaults)]);
    const differences = [];
    for (const name of [...names].sort()) {
      const oldValue = valueOf(before, name);
      const newValue = valueOf(after, name);
      const group = classify(oldValue, newValue);
      if (group === 'same') continue;
      const oldNotes = descriptions(before, name);
      const newNotes = descriptions(after, name);
      const searchable = [name, ...oldNotes.map(n => n.description), ...newNotes.map(n => n.description)];
      differences.push({ name, group, oldValue, newValue, oldNotes, newNotes,
        keywords: searchable.join(' ').toLowerCase() });
    }
    return differences;
  }

  function side(label, value, notes) {
    const cell = element('div');
    const valueLabel = value === undefined ? '清单无此项' : value ?? '待核实';
    cell.append(element('b', label), element('code', valueLabel));
    if (value === undefined) return cell;
    if (!notes.length) cell.append(element('p', '用途待核实'));
    for (const note of notes) {
      const source = element('small');
      if (note.url.startsWith('https://')) {
        const link = element('a', note.source);
        link.href = note.url;
        source.append(link);
      } else {
        source.textContent = note.source;
      }
      cell.append(element('p', note.description), source);
    }
    return cell;
  }

  const status = new Map([...groups, ['same', '默认值相同'], ['missing', '两侧均未收录']]);

  function renderLookup() {
    const result = byId('lookup-result');
    const name = byId('lookup-name').value.trim().toUpperCase();
    result.replaceChildren();
    if (!name) return;
    const before = builds.find(build => build.version === from.value);
    const after = builds.find(build => build.version === to.value);
    if (!before || !after || before === after) return;
    const oldValue = valueOf(before, name);
    const newValue = valueOf(after, name);
    const sides = element('div');
    sides.className = 'sides';
    sides.append(side('源版本', oldValue, descriptions(before, name)),
      side('目标版本', newValue, descriptions(after, name)));
    result.append(element('strong', status.get(classify(oldValue, newValue))), sides);
  }

  function renderRows() {
    const visible = rows.filter(row => row.group === selected &&
      row.keywords.includes(query.value.trim().toLowerCase()));
    const container = byId('rows');
    container.replaceChildren();
    for (const row of visible) {
      const section = element('section');
      const sides = element('div');
      sides.className = 'sides';
      sides.append(side('源版本', row.oldValue, row.oldNotes), side('目标版本', row.newValue, row.newNotes));
      section.append(element('h3', row.name), sides);
      container.append(section);
    }
    byId('result-count').textContent = visible.length ? '显示 ' + visible.length + ' 项' : '当前条件下没有匹配项';
    for (const [key, label] of groups) {
      buttons.get(key).setAttribute('aria-pressed', String(key === selected));
      if (key === selected) byId('group-title').textContent = label;
    }
    url.searchParams.set('from', from.value);
    url.searchParams.set('to', to.value);
    url.searchParams.set('group', selected);
    if (query.value) url.searchParams.set('q', query.value);
    else url.searchParams.delete('q');
    url.hash = '';
    byId('permalink').href = url.href;
    if (location.protocol !== 'file:') history.replaceState(null, '', url.href + location.hash);
  }

  function renderPair() {
    previousPair = { from: from.value, to: to.value };
    const before = builds.find(build => build.version === from.value);
    const after = builds.find(build => build.version === to.value);
    byId('from-platform').textContent = before?.source || '';
    byId('to-platform').textContent = after?.source || '';
    const valid = before && after && before !== after;
    byId('comparison').hidden = !valid;
    byId('notice').textContent = valid ? '' : '请选择两个不同的已收录基线版本。';
    if (!valid) return;
    renderLookup();
    rows = compare(before, after);
    for (const [key, label] of groups) {
      const count = rows.filter(row => row.group === key).length;
      buttons.get(key).replaceChildren(element('strong', count), document.createTextNode(label));
    }
    renderRows();
  }

  for (const [key] of groups) {
    const button = element('button');
    button.type = 'button';
    button.addEventListener('click', () => {
      selected = key;
      renderRows();
    });
    buttons.set(key, button);
    byId('counts').append(button);
  }
  for (const [select, fallback] of [[from, builds[0]], [to, builds.at(-1)]]) {
    select.add(new Option('请选择基线版本', ''));
    select.options[0].disabled = true;
    for (const build of builds) select.add(new Option(build.version, build.version));
    const requested = url.searchParams.get(select.id);
    const match = builds.find(build => build.version === requested || build.id === requested);
    select.value = requested === null ? fallback.version : match?.version ?? '';
    select.addEventListener('change', () => {
      const other = select === from ? to : from;
      if (select.value === other.value) other.value = previousPair[select.id];
      renderPair();
    });
  }
  byId('lookup-name').addEventListener('input', renderLookup);
  query.addEventListener('input', renderRows);
  renderPair();
})();
