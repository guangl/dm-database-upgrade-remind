(() => {
  const query = document.getElementById('query');
  const reset = document.getElementById('reset');
  const buttons = Array.from(document.querySelectorAll('[data-filter]'));
  const sections = Array.from(document.querySelectorAll('section[data-group]'), section => ({
    section,
    count: section.querySelector('small'),
    rows: Array.from(section.querySelector('tbody').rows, row => ({
      row,
      keywords: Array.from(row.cells[0].querySelectorAll('summary, .description'),
        element => element.textContent.toLowerCase())
    }))
  }));
  const aligned = document.querySelector('details.aligned');
  let openBeforeSearch;
  let category = '';

  function update() {
    const needle = query.value.trim().toLowerCase();
    if (aligned) {
      if (needle && openBeforeSearch === undefined) openBeforeSearch = aligned.open;
      if (!needle && openBeforeSearch !== undefined) {
        aligned.open = openBeforeSearch;
        openBeforeSearch = undefined;
      }
    }
    let total = 0;
    for (const { section, count, rows } of sections) {
      const selected = !category || section.dataset.group === category;
      let found = 0;
      for (const { row, keywords } of rows) {
        const match = selected && keywords.some(text => text.includes(needle));
        row.hidden = !match;
        if (match) found++;
      }
      section.classList.toggle('reveal', section.hidden && found > 0);
      section.hidden = found === 0;
      const fold = section.closest('details.aligned');
      if (fold) {
        fold.hidden = found === 0;
        if (needle) fold.open = found > 0;
      }
      count.textContent = found + ' 项';
      total += found;
    }
    for (const button of buttons) {
      button.setAttribute('aria-pressed', String(button.dataset.filter === category));
    }
    document.getElementById('matches').textContent = '显示 ' + total + ' 条记录';
    document.getElementById('empty').hidden = total !== 0;
    reset.disabled = !category && !query.value;
  }

  for (const button of buttons) {
    button.disabled = false;
    button.addEventListener('click', () => {
      category = category === button.dataset.filter ? '' : button.dataset.filter;
      update();
    });
  }
  query.addEventListener('input', update);
  reset.addEventListener('click', () => {
    category = '';
    query.value = '';
    update();
    query.focus();
  });
  document.querySelector('.controls').hidden = false;
  update();
})();
