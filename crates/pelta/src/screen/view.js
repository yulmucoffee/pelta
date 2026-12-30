const AGENTS = {
  claude: ['Claude Code', '#d97757'],
  codex: ['Codex', 'light-dark(#3941ff,#6681ff)'],
  antigravity: ['Antigravity', 'light-dark(#179f94,#2fa896)'],
};
const nameOf = (agent) => (agent ? own(AGENTS, agent)?.[0] || agent : T.me);
const colorOf = (agent) => own(AGENTS, agent || '')?.[1] || 'light-dark(#8a8a8a,#8f8f8f)';
const TONES = { done: 'var(--green)', ship: 'var(--dim)' };
const ICONS = {
  done: 'M21 12a9 9 0 1 1-18 0a9 9 0 1 1 18 0M8.4 12.2l2.5 2.5 4.9-5',
  ship: 'M8.6 14.8C9.2 9 13 4.3 20.4 3.6C19.7 11 15 14.8 9.2 15.4ZM8.8 11.3L5 11.8L7.6 8.3L11 7.8M12.7 15.2L12.2 19L15.7 16.4L16.2 13M7 16.5C5.2 17 4.4 18.5 4 20C5.5 19.6 7 18.8 7.5 17M15 9v.01',
  before: 'M14 6l-6 6 6 6',
  after: 'M10 6l6 6-6 6',
  back: 'M19 12H5M11 6l-6 6 6 6',
  gear: 'M10.2 5.3L10.4 2.9L13.6 2.9L13.8 5.3L15.4 6L17.3 4.5L19.5 6.7L18 8.6L18.7 10.2L21.1 10.4L21.1 13.6L18.7 13.8L18 15.4L19.5 17.3L17.3 19.5L15.4 18L13.8 18.7L13.6 21.1L10.4 21.1L10.2 18.7L8.6 18L6.7 19.5L4.5 17.3L6 15.4L5.3 13.8L2.9 13.6L2.9 10.4L5.3 10.2L6 8.6L4.5 6.7L6.7 4.5L8.6 6ZM15 12a3 3 0 1 1-6 0a3 3 0 1 1 6 0',
};
const SVG = 'http://www.w3.org/2000/svg';
const NOW_AT = 0.73, NOW_AT_NARROW = 0.9, NEXT = 48;
/** A line this short can still be seen, though its time would be less than a dot. */
const SHORTEST = 6;
const PROJECTS = 5, ROWS = 3, ROWS_OPEN = 6, YEARS = 12, ENTRIES = 8;
/** How long the timeline has to be still before what it shows is settled. */
const STILL = 160;
/** How near an edge the upright line begins to take the timeline along. */
const EDGE = 16;
const ABSENT = 0.35;
const HOME = { open: null, settings: false };

const $ = (id) => document.getElementById(id);
/** `end` is the time that stands where now does while the timeline has not been moved. `head` is the time the upright line was put on. `near` is the span before the year, which has no other time to show. */
const state = { ...HOME, span: TODAY, near: TODAY, end: null, head: null, by: 'project', all: false, whole: false, row: null, hover: null };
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
/** A time on any day of the week, told as shortly as that day allows. */
function moment(t) {
  const ago = Math.round((dayOf(scene.now) - dayOf(t)) / DAY);
  return ago > 1 ? `${weekday(t)} ${clock(t)}` : ago ? T.yesterday(clock(t)) : clock(t);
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
  const asked = D.projects.flatMap((project) => (project.inbox?.asked || []).map((ask) => ({ project, ask })));
  const [first] = asked.sort((a, b) => a.ask.at - b.ask.at);
  if (first) return { of: first.project.name, say: T.asks(first.ask.name), sub: first.ask.what };
  if (D.projects.length) return { say: T.clear };
  return { say: T.connected, sub: `${T.first}: ${T.sentence}`, act: [T.copy, (button) => navigator.clipboard.writeText(T.sentence).then(() => { button.textContent = T.copied; })] };
}

const endNow = (now) => (state.span === YEAR ? now : state.end ?? now);

/** Where each thing belongs now. What moves there and how is `move`'s part. */
function place() {
  const now = Date.now() / 1000, narrow = matchMedia('(max-width: 760px)').matches;
  const week = groupsOf(D.projects, state.by, now), year = yearsOf(D.projects, state.by, now), isYear = state.span === YEAR;
  const scales = scalesOf(now, D.projects), scale = scales[state.span], left = scale(endNow(now)) - 1, right = left + 1 / nowAt(narrow);
  // What is older than a week has a place only while it is in view.
  const has = (row) => row.some((line) => line.year || line.end >= weekFrom(now) || line.parts.some(([from, to]) => scale(to) > left && scale(from) < right));
  const groups = (isYear ? year : week.map((group) => ({ ...group, rows: group.rows.filter(has), newest: group.newest.filter(has) }))).filter((group) => group.rows.length);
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
  return { now, narrow, opened, at, labels, boxes, lines, sharing, hidden, scales, empty: !groups.length };
}

const seen = { at: new Map(), lines: new Map(), labels: new Map(), boxes: new Map(), span: TODAY, end: null };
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
  course = { from, to, span: [seen.span, state.span], end: [seen.end ?? scene.now, endNow(scene.now)], start: performance.now(), ms: still ? 0 : ms };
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
  seen.end = mix(...course.end, k);
  if (done === 1) {
    for (const key of seen.at.keys()) if (!scene.at.has(key)) seen.at.delete(key);
    for (const [kept, prefix] of [[seen.lines, ''], [seen.labels, 'label '], [seen.boxes, 'box ']]) for (const key of kept.keys()) if (!seen.at.has(prefix + key)) kept.delete(key);
  }
  draw();
  if (done < 1) frame = requestAnimationFrame(step);
}

const widthOf = () => $('axis').clientWidth;
const nowAt = (narrow) => (narrow ? NOW_AT_NARROW : NOW_AT);
const nowX = () => widthOf() * nowAt(scene.narrow);
function scaled(t, span = seen.span) {
  const i = Math.min(Math.floor(span), YEAR - 1);
  return mix(scene.scales[i](t), scene.scales[i + 1](t), span - i);
}
const X = (t) => nowX() * (1 + scaled(t) - scaled(seen.end));

/** The time that is `value` along, between the first day and now. */
function timeOf(value, span) {
  let low = farFrom(scene.now), high = scene.now;
  for (let i = 0; i < 32; i++) {
    const middle = (low + high) / 2;
    if (scaled(middle, span) < value) low = middle; else high = middle;
  }
  return high;
}
const timeAt = (x) => timeOf(scaled(seen.end) - 1 + x / nowX());
/** The `end` that brings a time to a place on the screen, as far as the timeline goes. Nothing means now. */
function endFor(t, x, span = seen.span) {
  const least = scaled(farFrom(scene.now), span) + 1, value = scaled(t, span) + 1 - x / nowX();
  return value >= 1 || least >= 1 ? null : timeOf(Math.max(value, least), span);
}
/** What fades where the edge of the screen comes near. */
const roomFor = (px) => clamp((widthOf() - X(scene.now) - px) / 24, 0, 1);

/** One icon where several would touch: a release says more than the merge it holds. */
function marksOf(lines) {
  const rank = (mark) => (mark.kind === 'done' ? 0 : 1), kept = [];
  const all = lines.flatMap((line) => line.marks.map((mark) => ({ ...mark, line, x: X(mark.at) })));
  for (const mark of all.sort((a, b) => rank(b) - rank(a) || b.at - a.at)) if (mark.x >= -8 && mark.x <= widthOf() + 8 && kept.every((other) => Math.abs(other.x - mark.x) >= 26)) kept.push(mark);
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
  if (line.state === 'open' && !scene.narrow) push(`M${X(scene.now) + 9} ${y}H${X(scene.now) + NEXT - 4}`, { next: true });
  return paths;
}

function draw() {
  const nowLine = Math.min(X(scene.now), widthOf());
  const at = seen.at, lines = [...seen.lines.values()].filter((line) => at.has(line.id));
  const lit = state.hover?.row ?? (scene.opened && state.row), dim = (line) => (lit && scene.sharing.get(line.id) !== lit ? 0.5 : 1);
  const rows = Map.groupBy(lines, (line) => scene.sharing.get(line.id) || line.id);
  const marks = [...rows.values()].flatMap(marksOf);

  keep($('svg'), lines.flatMap((line) => pathsOf(line, at, marks)), () => s('path', {}), (el, path) => {
    el.setAttribute('d', path.d);
    el.setAttribute('class', path.rest ? 'rest' : path.next ? 'next' : '');
    el.style.stroke = isUnder(path.line) ? colorOf(path.line.agent) : 'var(--rest)';
    el.style.opacity = path.o * dim(path.line);
  });
  keep($('marks'), marks.map((mark) => ({ ...mark, key: `${mark.line.id} ${mark.kind} ${mark.at}` })), (mark) => h('div', { class: 'mark' }, icon(mark.kind, TONES[mark.kind])), (el, mark) => {
    const { y, o } = at.get(mark.line.id);
    el.style.cssText = `left:${mark.x}px;top:${y}px;opacity:${o}`;
    el.firstChild.style.opacity = dim(mark.line);
    el.firstChild.style.color = isUnder(mark.line) ? TONES[mark.kind] : 'var(--rest)';
  });
  const heads = lines.filter((line) => !line.year && (line.live || line.state === 'open'));
  keep($('heads'), heads.map((line) => ({ key: line.id, line })), () => h('div', {}, h('i'), h('span')), (el, { line }) => {
    const { y, o } = at.get(line.id);
    el.className = line.live ? 'live' : 'idle';
    el.style.cssText = `left:${nowLine}px;top:${y}px;opacity:${o * dim(line) * roomFor(0)};--own:${isUnder(line) ? colorOf(line.agent) : 'var(--rest)'}`;
    el.lastChild.style.opacity = roomFor(NEXT + 40);
    el.lastChild.textContent = line.state === 'open' && roomFor(NEXT + 40) ? T.merge : '';
  });

  keep($('boxes'), [...seen.boxes.values()], (box) => h('button', { class: 'box', 'data-key': box.key }, h('span', { class: 'name cut' })), (el, box) => {
    const { y, o } = at.get(`box ${box.key}`);
    el.style.cssText = `top:${y}px;height:${box.tall}px;opacity:${o}`;
    el.firstChild.style.opacity = isThere(box.group.project) ? 1 : ABSENT;
    el.firstChild.textContent = box.group.project?.name || nameOf(box.group.agent);
    el.inert = !scene.at.has(`box ${box.key}`);
  });
  keep($('names'), [...seen.labels.values()], (label) => h('button', { class: 'row', 'data-key': label.key }), (el, label) => {
    const { y, o } = at.get(`label ${label.key}`), line = label.row[0];
    el.style.cssText = `top:${y}px;opacity:${o * dim(line) * (isThere(line.project) ? 1 : ABSENT)}`;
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
  $('now').style.cssText = `left:${nowLine}px;opacity:${roomFor(0)}`;
  $('head').hidden = !state.head || state.span === YEAR;
  if (state.head) $('head').style.cssText = `left:${X(state.head)}px;opacity:${isSeen(X(state.head)) ? 1 : 0}`;
  $('time').classList.toggle('year', state.span === YEAR);
  $('area').style.height = `${at.get('end').y}px`;
  $('more').style.cssText = `top:${at.get('more').y}px;opacity:${at.get('more').o}`;
  axis(heads.some((line) => line.state === 'open' && scene.at.has(line.id)));
}

const canMove = () => state.span !== YEAR;
/** With the upright line in place, only what it crosses keeps its colour, and a project not yet begun is faint. */
const isPointing = () => state.head && state.span !== YEAR;
const isUnder = (line) => !isPointing() || (line.start <= state.head && state.head <= line.end);
const isThere = (project) => !isPointing() || !project || project.work.hours.some(([hour]) => hour * HOUR <= state.head);
const isSeen = (x) => x >= -1 && x <= widthOf() + 1;
function labelOf({ row: [line], group, two }) {
  if (line.year) {
    const title = line.since ? T.since(monthDay(line.since)) : T.until(monthDay(line.last));
    if (scene.opened) return { logo: true, who: nameOf(line.agent), title };
    return { logo: group.by === 'agent', who: group.project?.name || nameOf(group.agent), title };
  }
  const byAgent = group.by === 'agent';
  const label = { logo: !byAgent, who: byAgent ? line.project.name : nameOf(line.agent), title: line.title };
  // The end of the line already says whether a goal is merged. How an ask went is worth a word.
  if (two) label.more = [line.tasks && T.tasks(line.tasks), own(T.work, line.state)].filter(Boolean).join(', ');
  return label;
}

function axis(hasNext) {
  const labels = [], wide = widthOf(), end = Math.min(X(scene.now), Math.max(nowX(), wide - 48));
  const add = (span, t, text, more) => {
    const o = clamp(1 - Math.abs(seen.span - span) * 2, 0, 1) * (more?.o ?? 1);
    if (o > 0) labels.push({ key: `${span} ${text} ${Math.round(t)}`, x: X(t), text, span, ...more, o });
  };
  const midnight = dayOf(scene.now), from = timeAt(0), edge = Math.round(from / (10 * MINUTE)) * 10 * MINUTE;
  const days = [], night = nightOf(scene.now, D.projects);
  for (let day = dayOf(from); day < timeAt(wide); day = dayOf(day, 1)) days.push(day);
  // The evening shows its hours only once the timeline is moved: before that, it is what leads up to today.
  const moved = clamp((1 - scaled(seen.end)) * 4, 0, 1);
  add(TODAY, from, moment(edge), { key: 'edge', x: 0, start: true });
  if (night) add(TODAY, night, T.night);
  for (const day of days) if (day < midnight) add(TODAY, day, weekday(day));
  for (const day of days) {
    for (let hour = 3; hour < 24; hour += 3) {
      const t = dayOf(day, 0, hour);
      if (t < scene.now) add(TODAY, t, clock(t), { o: t < midnight && t > todayFrom(scene.now) ? moved : 1 });
    }
  }
  for (const day of days) {
    for (const span of [1, 2]) add(span, dayOf(day, 0, 12), weekday(day));
    if (new Date(day * 1000).getDay() === 1) add(MONTH, day, monthDay(day));
  }
  const first = new Date(yearFrom(scene.now) * 1000);
  for (let i = 0; i < 12; i++) {
    const start = new Date(first.getFullYear(), first.getMonth() + i, 1) / 1000, until = new Date(first.getFullYear(), first.getMonth() + i + 1, 1) / 1000;
    add(YEAR, (start + until) / 2, month(start));
  }
  const kept = [], head = state.head && state.span !== YEAR && isSeen(X(state.head)) ? clamp(X(state.head), 44, wide - 44) : null;
  for (const label of labels) {
    if (head !== null && Math.abs(label.x + (label.start ? label.text.length * 4 : 0) - head) < 48 + label.text.length * 4) continue;
    const half = 4 + label.text.length * 4, left = label.start ? label.x : label.x - half, right = label.start ? label.x + half * 2 : label.x + half;
    if (left < -1 || right > end - 48 || kept.some((other) => other.span === label.span && other.right > left - 8 && other.left < right + 8)) continue;
    kept.push({ ...label, left, right });
  }
  if (head !== null) kept.push({ key: 'head', x: head, text: moment(state.head), o: 1, head: true });
  if (head === null || end - head > 96) kept.push({ key: 'now', x: end, text: X(scene.now) > wide ? T.toNow : T.now(clock(scene.now)), o: 1, now: true });
  if (!scene.narrow) kept.push({ key: 'next', x: end + NEXT, text: T.next, o: hasNext ? roomFor(NEXT + 40) : 0, start: true });
  keep($('axis'), kept, () => h('span'), (el, label) => {
    el.className = label.now ? 'now' : label.head ? 'at' : '';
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
      const { agent } = entry;
      if (mine(agent, `${project.folder}|${entry.line}`)) entries.push({ key: `${project.folder} ${i} ${entry.at}`, at: entry.at, agent, name, icon: entry.state === 'merged' ? 'done' : null, text: entry.title });
    });
    (project.work?.releases || []).forEach((release) => {
      const line = project.work.lines[release.line];
      if (line && mine(line.agent, `${project.folder}|${release.line}`)) entries.push({ key: `${project.folder} ${release.name}`, at: release.at, agent: line.agent, name, icon: 'ship', text: T.release(release.name) });
    });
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
    const who = entry.name ? [h('span', { class: 'cut' }, entry.name)] : [logo(entry.agent), nameOf(entry.agent)];
    el.replaceChildren(h('span', { class: 'when' }, entry.time || when(entry.at)), h('span', { class: 'who' }, ...who),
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
  keep($('bys'), Object.entries(T.by).map(([key, name]) => ({ key, name })), ({ key, name }) => h('button', { 'data-key': key, 'data-name': name }, name), (el, { key }) => el.setAttribute('aria-pressed', String(key === state.by)));
  $('span').value = state.span;
  const still = state.span === YEAR;
  $('before').disabled = still || scaled(endNow(scene.now), state.span) <= scaled(farFrom(scene.now), state.span) + 1.001;
  $('after').disabled = still || !state.end;
  $('today').disabled = still || !(state.end || state.head);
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
  const sign = JSON.stringify(D.links);
  if ($('settings').sign === sign) return;
  $('settings').sign = sign;
  const rows = [h('h2', {}, T.agents)];
  for (const [agent, link] of Object.entries(D.links || {})) {
    if (link === 'not installed') continue;
    const on = link === 'connected';
    rows.push(h('div', { class: 'setting' }, h('span', {}, T.hooks(nameOf(agent))), h('span', {}, on ? T.on : T.off),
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
  return mark.kind === 'done' ? `${mark.text} ${T.work.merged}` : mark.text;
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

let settling = 0;
/** The timeline is where the hand puts it. What it shows is settled once the hand is still. */
function hold(span, end) {
  if (state.hover) hover(null);
  seen.span = span;
  seen.end = end ?? scene.now;
  state.end = end;
  course.span = [seen.span, seen.span];
  course.end = [seen.end, seen.end];
  draw();
  clearTimeout(settling);
}
/** Moves everything that many pixels to the right, which brings back what was earlier. */
const drag = (px) => hold(seen.span, endFor(seen.end, nowX() + px));
const settle = (change = {}) => { settling = setTimeout(() => choose(change, 320), STILL); };

/** Puts the upright line on a time. On now, it is gone. */
function point(t) {
  state.head = t && X(scene.now) - X(t) > 6 ? Math.max(t, farFrom(scene.now)) : null;
  draw();
}
/** The `end` that keeps the upright line in view, which is the one there is unless the line would be lost. */
function endWith(head, span, end) {
  if (!head) return end;
  const x = nowX() * (1 + scaled(head, span) - scaled(end ?? scene.now, span));
  return isSeen(x) ? end : endFor(head, nowX() / 2, span);
}
/** The last day in view. */
function lastDay() {
  const span = state.span === YEAR ? state.near : state.span;
  return dayOf(state.end ? timeOf(scaled(state.end, span) - 1 + widthOf() / nowX(), span) - MINUTE : scene.now);
}
const endOn = (day, span) => (day >= dayOf(scene.now) ? null : endFor(dayOf(day, 1), widthOf(), span));

/** Another span of the same days. */
function look(span) {
  if (span === YEAR) return choose({ span, all: false, whole: false, row: null }, 800);
  const { head } = state, held = head && state.span !== YEAR && isSeen(X(head));
  const end = !state.end ? endWith(head, span, null) : held ? endFor(head, X(head), span) : endOn(lastDay(), span);
  choose({ span, near: span, end, all: false, whole: false, row: null }, 560 + 80 * Math.abs(span - state.span));
}
/** As many days earlier or later as are in view. */
const page = (way) => choose({ end: endOn(dayOf(lastDay(), way * SPANS[state.span]), state.span) });

function zoom(by, x) {
  if (state.span === YEAR) {
    if (by < 0) choose({ span: MONTH, near: MONTH });
    return;
  }
  const t = timeAt(x), span = clamp(seen.span + by, TODAY, YEAR - 0.6), next = span > YEAR - 0.8 ? YEAR : Math.min(Math.round(span), MONTH);
  hold(span, endFor(t, x, span));
  const near = Math.min(next, MONTH);
  settle({ span: next, near, end: endFor(t, x, near) });
}

function choose(change, ms = 560) {
  clearTimeout(settling);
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
$('span').append(...T.spans.map((name, i) => h('option', { value: i }, name)));
$('span').setAttribute('aria-label', T.span);
$('span').onchange = ({ target }) => {
  target.blur();
  look(Number(target.value));
};
for (const [id, way] of [['before', -1], ['after', 1]]) {
  $(id).append(icon(id));
  $(id).setAttribute('aria-label', T[id]);
  $(id).onclick = () => page(way);
}
$('today').textContent = T.today;
$('today').onclick = () => choose({ end: null, head: null });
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
const placeOf = (event) => event.clientX - $('axis').getBoundingClientRect().left;
let held = null;
/** Held against an edge, the upright line takes the timeline along. */
function carry() {
  if (!held?.pointing) return;
  const over = held.x < EDGE ? EDGE - held.x : Math.min(widthOf() - EDGE - held.x, 0);
  if (over && canMove()) {
    drag(clamp(over / 4, -24, 24));
    point(timeAt(clamp(held.x, 0, widthOf())));
  }
  requestAnimationFrame(carry);
}
$('time').addEventListener('pointerdown', (event) => {
  held = null;
  if (!event.isPrimary || event.button !== 0 || state.span === YEAR) return;
  const x = placeOf(event), ruler = event.target.closest('#axis'), onNow = event.target.closest('.now, #now');
  if (!ruler && !event.target.closest('#lines, .row, .box')) return;
  held = { x, y: event.clientY, points: Boolean(ruler || onNow || event.target.closest('#head')), moved: false };
  if (ruler && !onNow && x >= 0) { point(timeAt(x)); held.moved = true; follow(event); }
});
/** From here on the pointer is the timeline's, wherever it goes. */
function follow(event) {
  $('time').setPointerCapture(event.pointerId);
  $('time').classList.add(held.points ? 'pointing' : 'moving');
  if (state.hover) hover(null);
  held.pointing = held.points;
  if (held.pointing) requestAnimationFrame(carry);
}
$('time').addEventListener('pointermove', (event) => {
  if (!held) return;
  const x = placeOf(event), by = x - held.x;
  if (!held.moved) {
    if (Math.abs(by) < 4 || Math.abs(by) < Math.abs(event.clientY - held.y) || !(held.points || canMove())) return;
    held.moved = true;
    follow(event);
  }
  held.x = x;
  if (held.points) point(timeAt(clamp(x, 0, widthOf()))); else drag(by);
});
for (const end of ['pointerup', 'pointercancel']) {
  $('time').addEventListener(end, () => {
    if (held?.moved) settle();
    if (held) held.pointing = false;
    $('time').classList.remove('moving', 'pointing');
  });
}
$('time').addEventListener('click', (event) => {
  const dragged = held?.moved;
  held = null;
  if (dragged) return event.stopPropagation();
  if (event.target.closest('.now')) choose({ end: null, head: null });
  else if (event.target.closest('#lines') && state.span !== YEAR) point(timeAt(clamp(placeOf(event), 0, widthOf())));
}, true);
$('time').addEventListener('wheel', (event) => {
  if (event.ctrlKey) {
    event.preventDefault();
    zoom(clamp(event.deltaY, -40, 40) * 0.01, clamp(event.clientX - $('axis').getBoundingClientRect().left, 0, widthOf()));
  } else if (canMove() && Math.abs(event.deltaX) > Math.abs(event.deltaY)) {
    event.preventDefault();
    drag(-event.deltaX);
    settle();
  }
}, { passive: false });
$('area').onpointermove = (event) => { if (scene && !held?.moved && event.pointerType === 'mouse') hover(hoverAt(event)); };
$('area').onpointerleave = () => { if (scene && state.hover) hover(null); };
addEventListener('popstate', ({ state: place }) => arrive(place));
addEventListener('keydown', ({ key, altKey, ctrlKey, metaKey, target }) => {
  if (!scene || target === $('span') || altKey || ctrlKey || metaKey) return;
  if (key === 'Escape') { if (state.head) choose({ head: null }, 0); else if (state.open || state.settings) history.back(); }
  const way = { ArrowLeft: -1, ArrowRight: 1 }[key];
  if (!way || state.settings || state.span === YEAR) return;
  const t = Math.max((state.head ?? scene.now) + way * SPANS[state.span] * HOUR, farFrom(scene.now));
  const head = t < scene.now ? t : null;
  choose({ head, end: endWith(head ?? scene.now, state.span, state.end) }, 240);
});
addEventListener('resize', () => render());

document.documentElement.lang = locale;
Object.assign(state, history.state);
const events = new EventSource('events');
events.onmessage = ({ data }) => { const first = !D; D = JSON.parse(data); render(first ? 0 : 320); };
events.onerror = () => setTimeout(() => { if (events.readyState !== EventSource.OPEN) { $('gone').textContent = T.gone; $('gone').hidden = false; } }, 8000);
events.onopen = () => { $('gone').hidden = true; };
setInterval(() => { if (!course || performance.now() > course.start + course.ms) render(); }, 15000);
