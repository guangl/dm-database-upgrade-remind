(() => {
  'use strict';
  const byId = id => document.getElementById(id);
  const groups = [
    ['changed', '默认值变化'], ['added', '仅目标清单有'],
    ['removed', '仅源清单有'], ['unknown', '默认值待核实']
  ];
  const references = new Map([
    ['8.1.4.80', 'pack24'],
    ['8.1.4.116', 'pack6']
  ]);
  const manuals = {
    storage: ['达梦手册 · DM 物理存储结构', 'https://eco.dameng.com/document/dm/zh-cn/pm/physical-storage.html'],
    init: ['达梦手册 · 初始化参数', 'https://eco.dameng.com/document/dm/zh-cn/pm/dminit-parameters.html']
  };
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
    const pack = references.get(build.version);
    return upgradeCatalog.notes.filter(note => note.name === name && (
      Object.hasOwn(manuals, note.reference) ||
      (pack && (note.reference === 'both' || note.reference === pack))
    ));
  }

  function compare(before, after) {
    const names = new Set([...Object.keys(before.defaults), ...Object.keys(after.defaults)]);
    const differences = [];
    for (const name of [...names].sort()) {
      const oldValue = before.defaults[name];
      const newValue = after.defaults[name];
      let group;
      if (oldValue === undefined) group = 'added';
      else if (newValue === undefined) group = 'removed';
      else if (oldValue === null || newValue === null) group = 'unknown';
      else if (oldValue !== newValue) group = 'changed';
      else continue;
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
      if (Object.hasOwn(manuals, note.reference)) {
        const [title, href] = manuals[note.reference];
        const link = element('a', title);
        link.href = href;
        source.append(link);
      } else {
        source.textContent = '清单来源发行包注释';
      }
      cell.append(element('p', note.description), source);
    }
    return cell;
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
  query.addEventListener('input', renderRows);
  renderPair();
})();
