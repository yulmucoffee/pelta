const AGENTS = {
  claude: ['Claude Code', '#d97757'],
  codex: ['Codex', 'light-dark(#3941ff,#6681ff)'],
  antigravity: ['Antigravity', 'light-dark(#179f94,#2fa896)'],
};
const nameOf = (agent) => (agent ? own(AGENTS, agent)?.[0] || agent : T.me);
const colorOf = (agent) => own(AGENTS, agent || '')?.[1] || 'light-dark(#8a8a8a,#8f8f8f)';
const TONES = { done: 'var(--green)', ship: 'var(--dim)', pass: 'var(--green)', fail: 'var(--red)', blocked: 'var(--amber)', unavailable: 'var(--amber)' };
const CHECK = 'M21 12a9 9 0 1 1-18 0a9 9 0 1 1 18 0M8.4 12.2l2.5 2.5 4.9-5';
const ALERT = 'M21 12a9 9 0 1 1-18 0a9 9 0 1 1 18 0M12 8v4.5M12 16v.01';
const ICONS = {
  done: CHECK, pass: CHECK, fail: ALERT, blocked: ALERT, unavailable: ALERT,
  ship: 'M8.6 14.8C9.2 9 13 4.3 20.4 3.6C19.7 11 15 14.8 9.2 15.4ZM8.8 11.3L5 11.8L7.6 8.3L11 7.8M12.7 15.2L12.2 19L15.7 16.4L16.2 13M7 16.5C5.2 17 4.4 18.5 4 20C5.5 19.6 7 18.8 7.5 17M15 9v.01',
  back: 'M19 12H5M11 6l-6 6 6 6',
  gear: 'M10.2 5.3L10.4 2.9L13.6 2.9L13.8 5.3L15.4 6L17.3 4.5L19.5 6.7L18 8.6L18.7 10.2L21.1 10.4L21.1 13.6L18.7 13.8L18 15.4L19.5 17.3L17.3 19.5L15.4 18L13.8 18.7L13.6 21.1L10.4 21.1L10.2 18.7L8.6 18L6.7 19.5L4.5 17.3L6 15.4L5.3 13.8L2.9 13.6L2.9 10.4L5.3 10.2L6 8.6L4.5 6.7L6.7 4.5L8.6 6ZM15 12a3 3 0 1 1-6 0a3 3 0 1 1 6 0',
};
const SVG = 'http://www.w3.org/2000/svg';
const NOW_AT = 0.73, NOW_AT_NARROW = 0.9, NEXT = 48;
/** A line this short can still be seen, though its time would be less than a dot. */
const SHORTEST = 6;
const PROJECTS = 5, ROWS = 3, ROWS_OPEN = 6, YEARS = 12, ENTRIES = 8;
const HOME = { open: null, settings: false };

const $ = (id) => document.getElementById(id);
const state = { ...HOME, span: TODAY, by: 'project', all: false, whole: false, row: null, hover: null };
let D = null, scene = null;

function h(tag, props, ...kids) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(props || {})) {
    if (k.startsWith('on')) el.addEventListener(k.slice(2), v); else if (v !== undefined && v !== false) el.setAttribute(k, v);
  }
  el.append(...kids.filter((kid) => kid !== null && kid !== undefined && kid !== false));
  return el;
}
function s(tag, props) {
  const el = document.createElementNS(SVG, tag);
  for (const [k, v] of Object.entries(props)) el.setAttribute(k, v);
  return el;
}
function icon(name, color) {
  const el = s('svg', { viewBox: '0 0 24 24', 'aria-hidden': 'true', ...(color && { style: `color:${color}` }) });
  el.append(s('path', { d: ICONS[name] }));
  return el;
}
const logo = (agent) => h('i', { class: `logo ${own(AGENTS, agent || '') ? agent : 'other'}`, 'aria-hidden': 'true' });
/** An element made once for each key and kept, so focus and movement last while the data changes. */
function keep(parent, items, make, fill) {
  const had = parent.kept || new Map(), now = new Map();
  let before = null;
  for (const item of items) {
    const el = had.get(item.key) || make(item);
    now.set(item.key, el);
    fill(el, item);
    const place = before ? before.nextSibling : parent.firstChild;
    if (el !== place) parent.insertBefore(el, place);
    before = el;
  }
  for (const [key, el] of had) if (!now.has(key)) el.remove();
  parent.kept = now;
}

const locale = KO ? 'ko' : 'en';
const words = (options) => { const format = new Intl.DateTimeFormat(locale, options); return (t) => format.format(t * 1000); };
const monthDay = words({ month: KO ? 'long' : 'short', day: 'numeric' });
const month = words({ month: 'short' });
const weekdayName = words({ weekday: 'short' });
const weekday = (t) => (KO ? `${new Date(t * 1000).getDate()}일 ${weekdayName(t)}` : `${weekdayName(t)} ${new Date(t * 1000).getDate()}`);
function clock(t) {
  const at = new Date(t * 1000);
  return `${at.getHours()}:${String(at.getMinutes()).padStart(2, '0')}`;
}
const isToday = (t) => dayOf(t) === dayOf(scene.now);
const when = (t) => (isToday(t) ? clock(t) : `${monthDay(t)} ${clock(t)}`);
const range = (a, b) => (b - a < MINUTE ? when(a) : dayOf(a) === dayOf(b) ? `${when(a)}–${clock(b)}` : `${when(a)}–${when(b)}`);
function restFor(seconds) {
  const [size, unit] = seconds >= DAY ? [DAY, 'day'] : seconds >= HOUR ? [HOUR, 'hour'] : [MINUTE, 'minute'];
  return T.rest(Math.round(seconds / size), unit);
}

async function post(action, body) {
  await fetch(action, { method: 'POST', body });
}

function headline() {
  const stopped = [], unavailable = [];
  for (const project of D.projects) {
    const last = new Map();
    for (const request of project.requests) last.set(request.chain, request);
    for (const request of last.values()) {
      if (request.chain_state === 'stopped') stopped.push([project, request]);
      else if (request.chain_state === 'open' && request.state === 'unavailable') unavailable.push([project, request]);
    }
  }
  const [project, request] = stopped.at(-1) || unavailable.at(-1) || [];
  if (!request) {
    if (D.projects.length) return { say: T.clear };
    return { say: T.connected, sub: `${T.first}: ${T.sentence}`, act: [T.copy, (button) => navigator.clipboard.writeText(T.sentence).then(() => { button.textContent = T.copied; })] };
  }
  const agent = nameOf(kind(request.agent)), said = lastLine(request.answer);
  return {
    of: project.name,
    say: request.state === 'fail' ? T.rounds(agent) : request.state === 'blocked' ? T.blocked(agent) : T.unavailable(agent),
    // Pelta's own words stand alone. What an agent said is always shown as said by it.
    sub: request.note || (said && `${agent}: ${said}`),
    act: request.chain_state === 'stopped' && [T.resume, () => post('resume', `r${request.id}`)],
  };
}

/** Where each thing belongs now. What moves there and how is `move`'s part. */
function place() {
  const now = Date.now() / 1000, narrow = matchMedia('(max-width: 760px)').matches;
  const week = groupsOf(D.projects, state.by, now), year = yearsOf(D.projects, state.by, now), isYear = state.span === YEAR;
  const groups = isYear ? year : week;
  const opened = state.open && (groups.find((group) => group.key === state.open) || [...week, ...year].find((group) => group.key === state.open));
  if (state.open && !opened) state.open = null;
  const at = new Map(), labels = [], boxes = [];
  const lineUp = narrow ? 24 : 0;
  const put = (group, row, y, two) => {
    for (const line of row) at.set(line.id, { y: y + lineUp, o: 1 });
    labels.push({ key: row[0].id, row, group, two });
    at.set(`label ${row[0].id}`, { y, o: 1 });
  };
  let height = 0, hidden = 0;
  if (opened) {
    const rows = groups.includes(opened) ? opened.rows : [], most = state.all ? rows.length : ROWS_OPEN;
    const gap = rows.length > ROWS_OPEN && !narrow ? 40 : 72;
    rows.slice(0, most).forEach((row, i) => put(opened, row, 52 + i * gap, !isYear && gap === 72));
    hidden = Math.max(0, rows.length - ROWS_OPEN);
    height = 52 + (Math.min(rows.length, most) - 1) * gap + 52 + lineUp;
  } else if (isYear) {
    const gap = narrow ? 56 : 36;
    groups.slice(0, state.all ? undefined : YEARS).forEach((group, i) => { put(group, group.rows[0], 20 + i * gap, false); height = 20 + i * gap + 28 + lineUp; });
    hidden = Math.max(0, groups.length - YEARS);
  } else {
    const gap = narrow ? 56 : 32;
    for (const group of groups.slice(0, state.all ? undefined : PROJECTS)) {
      const rows = group.by === 'agent' ? group.newest.slice(0, Math.max(ROWS_OPEN, Math.floor(YEARS / groups.length))) : group.rows.slice(0, ROWS), tall = 52 + (rows.length - 1) * gap + 28 + lineUp;
      rows.forEach((row, i) => put(group, row, height + 52 + i * gap, false));
      boxes.push({ key: group.key, group, tall });
      at.set(`box ${group.key}`, { y: height, o: 1 });
      height += tall + 24;
    }
    hidden = Math.max(0, groups.length - PROJECTS);
  }
  at.set('more', { y: height, o: hidden ? 1 : 0 });
  at.set('end', { y: height + (hidden ? 40 : 0), o: 1 });
  const lines = labels.flatMap((label) => label.row);
  const sharing = new Map(labels.flatMap((label) => label.row.map((line) => [line.id, label.key])));
  return { now, narrow, opened, at, labels, boxes, lines, sharing, hidden, scales: scalesOf(now, D.projects), empty: !groups.length };
}

const seen = { at: new Map(), lines: new Map(), labels: new Map(), boxes: new Map(), span: TODAY };
let course = null, frame = 0;

/** Everything goes from where it is to where it belongs together, however often that changes on the way. */
function move(ms) {
  const from = new Map(), to = new Map(scene.at);
  for (const [key, it] of seen.at) {
    if (it.o < 0.01 && !to.has(key)) continue;
    from.set(key, it);
    if (!to.has(key)) to.set(key, { y: it.y, o: 0 });
  }
  for (const [key, it] of to) if (!from.has(key)) from.set(key, seen.at.size ? { y: it.y, o: 0 } : it);
  for (const line of scene.lines) seen.lines.set(line.id, line);
  for (const label of scene.labels) seen.labels.set(label.key, label);
  for (const box of scene.boxes) seen.boxes.set(box.key, box);
  const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
  course = { from, to, span: [seen.span, state.span], start: performance.now(), ms: still ? 0 : ms };
  cancelAnimationFrame(frame);
  step(performance.now());
}
function step(time) {
  const done = course.ms ? clamp((time - course.start) / course.ms, 0, 1) : 1, k = 1 - (1 - done) ** 4;
  for (const [key, to] of course.to) {
    const from = course.from.get(key);
    seen.at.set(key, { y: mix(from.y, to.y, k), o: mix(from.o, to.o, k) });
  }
  seen.span = mix(...course.span, k);
  if (done === 1) {
    for (const key of seen.at.keys()) if (!scene.at.has(key)) seen.at.delete(key);
    for (const [kept, prefix] of [[seen.lines, ''], [seen.labels, 'label '], [seen.boxes, 'box ']]) for (const key of kept.keys()) if (!seen.at.has(prefix + key)) kept.delete(key);
  }
  draw();
  if (done < 1) frame = requestAnimationFrame(step);
}

const widthOf = () => $('axis').clientWidth;
const nowX = () => widthOf() * (scene.narrow ? NOW_AT_NARROW : NOW_AT);
function X(t) {
  const i = Math.min(Math.floor(seen.span), YEAR - 1);
  return nowX() * mix(scene.scales[i].at(t), scene.scales[i + 1].at(t), seen.span - i);
}

/** One icon where several would touch: a release says more than the merge it holds. */
function marksOf(lines) {
  const rank = (mark) => (mark.kind === 'done' ? 0 : 1), kept = [];
  const all = lines.flatMap((line) => line.marks.map((mark) => ({ ...mark, line, x: X(mark.at) })));
  for (const mark of all.sort((a, b) => rank(b) - rank(a) || b.at - a.at)) if (mark.x >= -8 && kept.every((other) => Math.abs(other.x - mark.x) >= 26)) kept.push(mark);
  return kept;
}

/** The bend from the line a goal began on. It always leans the same way, and is left out where it has no room or would cross another line. */
function bendOf(line, at, marks) {
  const source = line.from && at.get(line.from.line.id), start = X(line.start);
  if (!source || source.o < 0.5 || (line.from.line.state === 'merged' && line.from.at > line.from.line.end)) return null;
  const { y } = at.get(line.id), rise = source.y - y, room = Math.max(X(line.end), start) - start;
  if (!rise || room <= 20) return null;
  const width = Math.min(clamp(Math.abs(rise) * 1.3, 24, 96), room), clear = 14 + width * 0.47;
  const inTheWay = marks.find((mark) => mark.line === line.from.line && mark.x > start - 14 && mark.x < start + clear);
  const x = inTheWay ? inTheWay.x - clear : start;
  const crosses = scene.lines.some((other) => {
    const between = at.get(other.id).y;
    return between > Math.min(y, source.y) + 1 && between < Math.max(y, source.y) - 1 && X(other.start) < x + width && X(other.end) > x;
  });
  return crosses ? null : { x, y: source.y, width };
}

function pathsOf(line, at, marks) {
  const { y, o } = at.get(line.id), bend = bendOf(line, at, marks), paths = [];
  const begin = bend ? bend.x + bend.width : -60, X0 = (t) => Math.max(X(t), begin);
  const push = (d, extra) => paths.push({ key: `${line.id} ${paths.length}`, d, o, line, ...extra });
  if (bend) push(`M${bend.x} ${bend.y}C${bend.x + bend.width / 2} ${bend.y} ${bend.x + bend.width / 2} ${y} ${begin} ${y}`);
  const rest = (a, b) => { if (X0(b) - X0(a) > 5) push(`M${X0(a) + 6} ${y}H${X0(b) - 3}`, { rest: true }); };
  if (line.from) rest(line.start, line.parts[0][0]);
  line.parts.forEach(([from, to], i) => {
    if (i) rest(line.parts[i - 1][1], from);
    const right = Math.max(X0(to), begin), least = i < line.parts.length - 1 ? 3 : line.state === 'merged' ? SHORTEST + 12 : SHORTEST;
    if (X(to) >= begin || !bend) push(`M${Math.max(Math.min(X0(from), right - least), begin)} ${y}H${right}`);
  });
  const last = line.parts.at(-1)[1], left = Math.max(...scene.lines.map((other) => (other.from?.line.id === line.id && line.state === 'direct' ? other.from.at : 0)));
  if (line.state === 'open' && !line.live) rest(last, scene.now); else if (left > last) rest(last, left);
  if (line.state === 'open' && !scene.narrow) push(`M${nowX() + 9} ${y}H${nowX() + NEXT - 4}`, { next: true });
  for (const talk of line.talks) {
    const asker = at.get(line.under.id);
    if (!asker) continue;
    const slope = Math.min(12, Math.max(4, (X(talk.answered || scene.now) - X(talk.asked)) / 2));
    push(`M${X(talk.asked) - slope} ${asker.y}L${X(talk.asked)} ${y}`, { talk: true, agent: line.under.agent });
    if (talk.answered) push(`M${X(talk.answered)} ${y}L${X(talk.answered) + slope} ${asker.y}`, { talk: true });
  }
  return paths;
}

function statusOf(line) {
  if (line.under) return own(T.state, line.answer) || line.answer;
  return line.waits ? T.waits[line.waits] : own(T.work, line.state);
}

function draw() {
  const at = seen.at, lines = [...seen.lines.values()].filter((line) => at.has(line.id));
  const lit = state.hover?.row ?? (scene.opened && state.row), dim = (line) => (lit && scene.sharing.get(line.id) !== lit ? 0.5 : 1);
  const rows = Map.groupBy(lines, (line) => scene.sharing.get(line.id) || line.id);
  const marks = [...rows.values()].flatMap(marksOf);

  keep($('svg'), lines.flatMap((line) => pathsOf(line, at, marks)), () => s('path', {}), (el, path) => {
    el.setAttribute('d', path.d);
    el.setAttribute('class', path.rest ? 'rest' : path.next ? 'next' : path.talk ? 'talk' : '');
    el.style.stroke = colorOf(path.agent ?? path.line.agent);
    el.style.opacity = path.o * dim(path.line);
  });
  keep($('marks'), marks.map((mark) => ({ ...mark, key: `${mark.line.id} ${mark.kind} ${mark.at}` })), (mark) => h('div', { class: 'mark' }, icon(mark.kind, TONES[mark.kind])), (el, mark) => {
    const { y, o } = at.get(mark.line.id);
    el.style.cssText = `left:${mark.x}px;top:${y}px;opacity:${o}`;
    el.firstChild.style.opacity = dim(mark.line);
  });
  const heads = lines.filter((line) => !line.year && (line.live || line.state === 'open'));
  keep($('heads'), heads.map((line) => ({ key: line.id, line })), () => h('div', {}, h('i'), h('span')), (el, { line }) => {
    const { y, o } = at.get(line.id);
    el.className = line.live ? 'live' : 'idle';
    el.style.cssText = `left:${nowX()}px;top:${y}px;opacity:${o * dim(line)};--own:${colorOf(line.agent)}`;
    el.lastChild.textContent = line.state === 'open' ? T.merge : '';
  });

  keep($('boxes'), [...seen.boxes.values()], (box) => h('button', { class: 'box', 'data-key': box.key }, h('span', { class: 'name cut' })), (el, box) => {
    const { y, o } = at.get(`box ${box.key}`);
    el.style.cssText = `top:${y}px;height:${box.tall}px;opacity:${o}`;
    el.firstChild.textContent = box.group.project?.name || nameOf(box.group.agent);
    el.inert = !scene.at.has(`box ${box.key}`);
  });
  keep($('names'), [...seen.labels.values()], (label) => h('button', { class: 'row', 'data-key': label.key }), (el, label) => {
    const { y, o } = at.get(`label ${label.key}`), line = label.row[0];
    el.style.cssText = `top:${y}px;opacity:${o * dim(line)}`;
    el.className = `row${line.live ? ' live' : ''}${line.year ? ' year' : ''}`;
    el.inert = !scene.at.has(`label ${label.key}`);
    el.setAttribute('aria-pressed', String(Boolean(scene.opened) && state.row === label.key));
    const text = labelOf(label), sign = JSON.stringify([line.agent, text]);
    if (el.sign === sign) return;
    el.sign = sign;
    el.replaceChildren(h('span', { class: 'who' }, text.logo && logo(line.agent), h('span', { class: 'cut' }, text.who)),
      h('span', { class: 'what' }, h('span', { class: 'title' }, h('span', { class: 'cut' }, text.title), text.status && h('span', {}, text.status)), text.more && h('small', {}, text.more)));
    el.title = line.year ? '' : line.title;
  });
  $('now').style.left = `${nowX()}px`;
  $('area').style.height = `${at.get('end').y}px`;
  $('more').style.cssText = `top:${at.get('more').y}px;opacity:${at.get('more').o}`;
  axis(heads.some((line) => line.state === 'open' && scene.at.has(line.id)));
}

function labelOf({ row: [line], group, two }) {
  if (line.year) {
    const title = line.since ? T.since(monthDay(line.since)) : T.until(monthDay(line.last));
    if (scene.opened) return { logo: true, who: nameOf(line.agent), title };
    return { logo: group.by === 'agent', who: group.project?.name || nameOf(group.agent), title };
  }
  const byAgent = group.by === 'agent';
  const label = { logo: !byAgent, who: byAgent ? line.project.name : nameOf(line.agent), title: line.title };
  // The end of the line already says whether a goal is merged. How an ask went is worth a word.
  if (two) label.more = [line.tasks && T.tasks(line.tasks), statusOf(line)].filter(Boolean).join(', ');
  else if (line.under || line.waits) label.status = statusOf(line);
  return label;
}

function axis(hasNext) {
  const labels = [], end = nowX();
  const add = (span, t, text, start) => {
    const o = clamp(1 - Math.abs(seen.span - span) * 2, 0, 1);
    if (o > 0) labels.push({ key: `${span} ${text} ${Math.round(t)}`, x: X(t), text, o, span, start });
  };
  const [today, ...days] = scene.scales, year = days.pop();
  const dated = dayOf(today.from) === dayOf(scene.now) ? clock(today.from) : T.yesterday(clock(today.from));
  add(TODAY, today.from, dated, true);
  if (today.nights.length > 2) add(TODAY, today.nights[Math.floor(today.nights.length / 2)], T.night);
  for (let t = dayOf(scene.now); t < scene.now; t += 3 * HOUR) if (t > dayOf(scene.now)) add(TODAY, t, clock(t));
  days.forEach((scale, i) => { for (let t = scale.from; t < scene.now; t = dayOf(t, 1)) add(i + 1, dayOf(t, 0, 12), weekday(t)); });
  const first = new Date(year.from * 1000);
  for (let i = 0; i < 12; i++) {
    const from = new Date(first.getFullYear(), first.getMonth() + i, 1) / 1000, until = new Date(first.getFullYear(), first.getMonth() + i + 1, 1) / 1000;
    add(YEAR, (from + until) / 2, month(from));
  }
  const kept = [];
  for (const label of labels) {
    const half = 4 + label.text.length * 4, left = label.start ? label.x : label.x - half, right = label.start ? label.x + half * 2 : label.x + half;
    if (left < -1 || right > end - 48 || kept.some((other) => other.span === label.span && other.right > left - 8)) continue;
    kept.push({ ...label, right });
  }
  kept.push({ key: 'now', x: end, text: T.now(clock(scene.now)), o: 1, now: true });
  if (!scene.narrow) kept.push({ key: 'next', x: end + NEXT, text: T.next, o: hasNext ? 1 : 0, start: true });
  keep($('axis'), kept, () => h('span'), (el, label) => {
    el.className = label.now ? 'now' : '';
    el.textContent = label.text;
    el.style.cssText = `left:${label.x}px;opacity:${label.o};transform:translateX(${label.start ? 0 : -50}%)`;
  });
}

function logOf(group) {
  if (state.span === YEAR) {
    const weeks = D.projects.filter((project) => !group.project || project === group.project).flatMap((project) => (project.work?.weeks || []).map((week) => ({ project, week })));
    if (!group.project) return [];
    return weeks.map(({ week: [at, title, n] }) => ({ key: `week ${at}`, at, time: monthDay(at), agent: group.rows[0][0].agent, plain: true, text: title + (n > 1 ? T.others(n - 1) : '') }));
  }
  const row = state.row && group.rows.find((some) => some[0].id === state.row), of = row && new Set(row.map((line) => line.id));
  const entries = [];
  for (const project of D.projects) {
    if (group.project && project !== group.project) continue;
    const name = group.project ? null : project.name;
    const mine = (agent, id) => (group.project || agent === group.agent) && (!of || of.has(id));
    project.work?.log.forEach((entry, i) => {
      const agent = kind(entry.agent);
      if (mine(agent, `${project.folder}|${entry.line}`)) entries.push({ key: `${project.folder} ${i} ${entry.at}`, at: entry.at, agent, name, icon: entry.state === 'merged' ? 'done' : null, text: entry.title });
    });
    (project.work?.releases || []).forEach((release) => {
      const line = project.work.lines[release.line];
      if (line && mine(kind(line.agent), `${project.folder}|${release.line}`)) entries.push({ key: `${project.folder} ${release.name}`, at: release.at, agent: kind(line.agent), name, icon: 'ship', text: T.release(release.name) });
    });
    for (const line of group.rows.flat()) {
      if (!line.under || line.project !== project || (of && !of.has(line.id) && !of.has(line.under.id))) continue;
      for (const request of project.requests) {
        if (kind(request.agent) !== line.agent || !line.talks.some((talk) => talk.asked === request.asked)) continue;
        entries.push({ key: `${project.folder} ask ${request.id}`, at: request.asked, agent: line.under.agent, to: line.agent, name, text: request.body });
        if (request.answered) entries.push({ key: `${project.folder} answer ${request.id}`, at: request.answered, agent: line.agent, to: line.under.agent, name, icon: request.state, text: [request.note && `Pelta: ${request.note}`, request.answer].filter(Boolean).join('\n') || T.state[request.state] });
      }
    }
  }
  return entries.sort((a, b) => b.at - a.at);
}

const unfolded = new Set();
function log() {
  const group = scene.opened, entries = group && !state.settings ? logOf(group) : [];
  $('log').hidden = !entries.length;
  $('log-name').textContent = T.log;
  keep($('entries'), state.whole ? entries : entries.slice(0, ENTRIES), (entry) => h('button', { class: 'entry', 'data-key': entry.key }), (el, entry) => {
    const sign = JSON.stringify([entry, isToday(entry.at)]);
    if (el.sign === sign) return;
    el.sign = sign;
    const who = entry.name ? [h('span', { class: 'cut' }, entry.name)] : [logo(entry.agent), nameOf(entry.agent), entry.to !== undefined && h('span', {}, '›'), entry.to !== undefined && logo(entry.to)];
    el.replaceChildren(h('span', { class: 'when' }, entry.time || when(entry.at)), h('span', { class: 'who' }, ...who.filter(Boolean)),
      h('span', { class: 'what' }, entry.icon ? icon(entry.icon, TONES[entry.icon]) : !entry.plain && h('i', { class: 'bullet' }), h('span', { class: `text${unfolded.has(entry.key) ? ' whole' : ''}` }, entry.text)));
  });
  $('rest').hidden = entries.length <= ENTRIES;
  $('rest').textContent = state.whole ? T.less : T.more(entries.length - ENTRIES);
}

function header() {
  const top = state.settings ? { say: T.settings } : scene.opened ? { say: scene.opened.project?.name || nameOf(scene.opened.agent) } : headline();
  $('say').replaceChildren(...[top.of && h('span', {}, top.of), top.say].filter(Boolean));
  $('sub').hidden = !top.sub;
  $('sub').textContent = $('sub').title = top.sub || '';
  $('act').hidden = !top.act;
  if (top.act) { $('act').textContent = top.act[0]; $('act').onclick = () => top.act[1]($('act')); }
  $('back').hidden = !state.settings && !scene.opened;
  $('gear').style.visibility = state.settings ? 'hidden' : '';
  $('bys').style.visibility = scene.opened ? 'hidden' : '';
  document.querySelector('.tabs').style.visibility = state.settings ? 'hidden' : '';
  for (const [parent, names, chosen] of [[$('bys'), Object.entries(T.by), state.by], [$('spans'), T.spans.map((name, i) => [i, name]), state.span]]) {
    keep(parent, names.map(([key, name]) => ({ key, name })), ({ key, name }) => h('button', { 'data-key': key, 'data-name': name }, name), (el, { key }) => el.setAttribute('aria-pressed', String(key === chosen)));
  }
}

function render(ms = 0) {
  if (!D) return;
  scene = place();
  header();
  $('time').hidden = state.settings || !D.projects.length;
  $('settings').hidden = !state.settings;
  if (state.settings) return panel();
  $('none').hidden = !scene.empty && !(scene.opened && !scene.labels.length);
  $('none').textContent = T.nothing;
  $('more').hidden = !scene.hidden;
  $('more').textContent = state.all ? T.less : T.more(scene.hidden);
  log();
  move(ms);
}

function panel() {
  const sign = JSON.stringify([D.agents, D.links]);
  if ($('settings').sign === sign) return;
  $('settings').sign = sign;
  const rows = [h('h2', {}, T.agents)];
  for (const agent of D.agents || []) {
    const status = !agent.trouble ? T.ready : own(T, agent.trouble) || agent.trouble;
    rows.push(h('div', { class: 'setting' }, h('span', {}, nameOf(kind(agent.name))), h('span', { class: 'cut' }, status, agent.command && ' ', agent.command && h('code', {}, agent.command))));
  }
  for (const [agent, link] of Object.entries(D.links || {})) {
    if (link === 'not installed') continue;
    const on = link === 'connected';
    rows.push(h('div', { class: 'setting' }, h('span', {}, T.hooks(nameOf(kind(agent)))), h('span', {}, on ? T.on : T.off),
      h('button', { class: 'act', onclick: () => post(on ? 'disconnect' : 'connect', agent) }, on ? T.disconnect : T.connect)));
  }
  $('settings').replaceChildren(...rows);
}

/** What is under the pointer, in words: a line's own meaning shows only when someone asks for it. */
function hoverAt(event) {
  const box = $('lines').getBoundingClientRect(), x = event.clientX - box.left, y = event.clientY - box.top;
  const label = event.target.closest?.('.row');
  if (label) return { row: label.dataset.key };
  if (x < 0) return null;
  const near = scene.lines.map((line) => ({ line, far: Math.abs(seen.at.get(line.id).y - y) })).filter(({ far }) => far <= 14);
  const lines = near.map(({ line }) => line);
  if (!lines.length) return null;
  const row = scene.sharing.get(lines[0].id), mark = marksOf(lines).find((one) => Math.abs(one.x - x) <= 13);
  if (mark) return { row, x: mark.x, y, line: mark.line, text: wordsFor(mark), time: when(mark.at) };
  for (const line of lines) {
    if (x < X(line.start) - 4 || x > X(line.end) + 6) continue;
    const i = line.parts.findIndex(([, to]) => x <= Math.max(X(to), 0) + 2), part = line.parts[i];
    if (part && x >= X(part[0]) - 3) return { row, x, y, line, text: line.year ? labelText(line) : line.title, time: line.year ? '' : part[1] === scene.now ? T.since(when(part[0])) : range(...part) };
    if (i === 0) return { row, x, y, line, text: T.follows(line.from.line.title), time: when(line.from.at) };
    const from = (part ? line.parts[i - 1] : line.parts.at(-1))[1], to = part ? part[0] : line.end;
    return { row, x, y, line, text: restFor(to - from), time: part ? (line.year ? `${monthDay(from)}–${monthDay(to)}` : range(from, to)) : T.since(when(from)) };
  }
  return null;
}
const labelText = (line) => (line.since ? T.since(monthDay(line.since)) : `${monthDay(line.start)}–${monthDay(line.last)}`);
function wordsFor(mark) {
  if (mark.kind === 'ship') return T.release(mark.text);
  return mark.kind === 'done' ? `${mark.text} ${T.work.merged}` : [T.state[mark.kind], mark.text].filter(Boolean).join(': ');
}
function hover(found) {
  const same = found?.row === state.hover?.row;
  state.hover = found;
  $('tip').hidden = !found?.text;
  if (found?.text) {
    const name = state.by === 'agent' || found.line.year ? found.line.project?.name || nameOf(found.line.agent) : nameOf(found.line.agent);
    $('tip').replaceChildren(h('span', { class: 'who' }, logo(found.line.agent), name), h('span', {}, found.text), ...(found.time ? [h('small', {}, found.time)] : []));
    const left = $('lines').offsetLeft, wide = $('area').clientWidth;
    $('tip').style.left = `${clamp(left + found.x + 12, 0, wide - $('tip').offsetWidth - 8)}px`;
    $('tip').style.top = `${found.y + 18}px`;
  }
  if (!same) draw();
}

function choose(change, ms = 560) {
  Object.assign(state, change, { hover: null });
  $('tip').hidden = true;
  render(ms);
}
/** Opening is a step in the browser's history, so its own Back button closes it. */
function visit(place) {
  history.pushState({ ...HOME, ...place }, '');
  arrive(history.state);
}
function arrive(place) {
  scrollTo(0, 0);
  choose({ ...HOME, ...place, all: false, whole: false, row: null });
}

$('gear').append(icon('gear'));
$('gear').setAttribute('aria-label', T.settings);
$('gear').onclick = () => visit({ settings: true });
$('back').append(icon('back'));
$('back').setAttribute('aria-label', T.back);
$('back').onclick = () => history.back();
$('bys').onclick = ({ target }) => target.dataset.key && choose({ by: target.dataset.key, all: false });
$('spans').onclick = ({ target }) => target.dataset.key && choose({ span: Number(target.dataset.key), all: false, whole: false, row: null }, 560 + 80 * Math.abs(Number(target.dataset.key) - state.span));
$('boxes').onclick = ({ target }) => { const box = target.closest('.box'); if (box) visit({ open: box.dataset.key }); };
$('names').onclick = ({ target }) => {
  const label = scene.labels.find(({ key }) => key === target.closest('.row')?.dataset.key);
  if (!label) return;
  if (!scene.opened) visit({ open: label.group.key });
  else if (state.span !== YEAR) choose({ row: state.row === label.key ? null : label.key, whole: false }, 0);
};
$('more').onclick = () => choose({ all: !state.all });
$('rest').onclick = () => choose({ whole: !state.whole }, 0);
$('entries').onclick = ({ target }) => {
  const entry = target.closest('.entry');
  if (!entry || String(getSelection())) return;
  const key = entry.dataset.key;
  if (!unfolded.delete(key)) unfolded.add(key);
  entry.querySelector('.text').classList.toggle('whole');
};
$('area').onpointermove = (event) => { if (scene && event.pointerType === 'mouse') hover(hoverAt(event)); };
$('area').onpointerleave = () => { if (scene && state.hover) hover(null); };
addEventListener('popstate', ({ state: place }) => arrive(place));
addEventListener('keydown', ({ key }) => { if (key === 'Escape' && (state.open || state.settings)) history.back(); });
addEventListener('resize', () => render());

document.documentElement.lang = locale;
Object.assign(state, history.state);
const events = new EventSource('events');
events.onmessage = ({ data }) => { const first = !D; D = JSON.parse(data); render(first ? 0 : 320); };
events.onerror = () => setTimeout(() => { if (events.readyState !== EventSource.OPEN) { $('gone').textContent = T.gone; $('gone').hidden = false; } }, 8000);
events.onopen = () => { $('gone').hidden = true; };
setInterval(() => { if (!course || performance.now() > course.start + course.ms) render(); }, 15000);
