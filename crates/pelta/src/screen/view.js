const AGENTS = {
  claude: ['Claude Code', '#d97757'],
  codex: ['Codex', 'light-dark(#3941ff,#6681ff)'],
  antigravity: ['Antigravity', 'light-dark(#179f94,#2fa896)'],
};
const nameOf = (agent) => (agent ? own(AGENTS, agent)?.[0] || agent : T.me);
const colorOf = (agent) => own(AGENTS, agent || '')?.[1] || 'light-dark(#8a8a8a,#8f8f8f)';
const TONES = { done: 'var(--green)', ship: 'var(--dim)', drop: 'var(--red)' };
const ICONS = {
  done: 'M21 12a9 9 0 1 1-18 0a9 9 0 1 1 18 0M8.4 12.2l2.5 2.5 4.9-5',
  drop: 'M21 12a9 9 0 1 1-18 0a9 9 0 1 1 18 0M9 9l6 6M15 9l-6 6',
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
const PROJECTS = 5, ROWS = 7, YEARS = 12, ENTRIES = 8, JOBS = 4;
/** How far under its line a branch runs, and the room its two bends take. */
const LANE = 28, BEND = 32;
/** How long the timeline has to be still before what it shows is settled. */
const STILL = 160;
/** How near an edge the upright line begins to take the timeline along. */
const EDGE = 16;
const ABSENT = 0.35;
const HOME = { open: null, settings: false };

const $ = (id) => document.getElementById(id);
/** `end` is the time that stands where now does while the timeline has not been moved. `head` is the time the upright line was put on. `near` is the span before the year, which has no other time to show. */
const state = { ...HOME, span: TODAY, near: TODAY, end: null, head: null, by: 'project', all: false, whole: false, busy: false, learned: false, row: null, hover: null };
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
const range = (a, b) => (b - a < MINUTE ? when(a) : dayOf(a) === dayOf(b) ? `${when(a)}–${clock(b)}` : `${when(a)}–${isToday(b) ? `${T.today} ` : ''}${when(b)}`);
function restFor(seconds) {
  const [size, unit] = seconds >= DAY ? [DAY, 'day'] : seconds >= HOUR ? [HOUR, 'hour'] : [MINUTE, 'minute'];
  return T.rest(Math.round(seconds / size), unit);
}

async function post(action, body) {
  await fetch(action, { method: 'POST', body });
}

const told = () => D.projects.flatMap((project) => project.told.work.map((job) => ({ project, job })));
const isBlocked = (job) => Boolean(job.blocked) && (job.state === 'working' || job.state === 'yours');
/** What waits for the person comes first: a teammate's request, then what an agent is stuck on, then what is theirs to look at. */
function headline() {
  const asks = D.projects.flatMap((project) => project.told.asks.map((ask) => ({ project, ask }))).sort((a, b) => a.ask.at - b.ask.at);
  if (asks.length) return { of: asks[0].project.name, say: T.asks(asks[0].ask.from), sub: asks[0].ask.what };
  const mine = jobs().filter(({ job }) => !job.person), first = mine.find(({ job }) => isBlocked(job)) || mine.find(({ job }) => job.state === 'yours');
  if (first) return { of: first.project.name, say: isBlocked(first.job) ? T.stuck : T.turn, sub: first.job.blocked || first.job.goal };
  if (D.projects.length) return { say: T.clear };
  return { say: T.connected, sub: `${T.first}: ${T.sentence}`, act: [T.copy, (button) => navigator.clipboard.writeText(T.sentence).then(() => { button.textContent = T.copied; })] };
}

/** What is going on now, and what was put off. Work left for a week is only on the timeline. */
function jobs() {
  const rank = ({ job }) => (isBlocked(job) ? 0 : { yours: 1, working: 2, waiting: 3 }[job.state]) + (job.person ? 4 : 0);
  const recent = weekFrom(Date.now() / 1000);
  return told().filter(({ job }) => job.state === 'waiting' || ((job.state === 'working' || job.state === 'yours') && job.at >= recent)).sort((a, b) => rank(a) - rank(b) || b.job.at - a.job.at);
}

const endNow = (now) => (state.span === YEAR ? now : state.end ?? now);

/** Where each thing belongs now. What moves there and how is `move`'s part. */
function place() {
  const now = Date.now() / 1000, narrow = matchMedia('(max-width: 760px)').matches;
  const week = groupsOf(D.projects, state.by, now), year = yearsOf(D.projects, state.by, now), isYear = state.span === YEAR;
  const scales = scalesOf(now, D.projects), scale = scales[state.span], left = scale(endNow(now)) - 1, right = left + 1 / nowAt(narrow);
  // What is older than a week has a place only while it is in view.
  const isNear = (task) => task.end >= weekFrom(now) || (scale(task.end) > left && scale(task.start) < right), has = (row) => row.tasks.some(isNear);
  const laneOf = (row) => (!isYear && row.branches.some(isNear) ? LANE : 0);
  const groups = (isYear ? year : week.map((group) => ({ ...group, rows: group.rows.filter(has), whole: group.whole.filter(has) }))).filter((group) => group.rows.length);
  const opened = state.open && (groups.find((group) => group.key === state.open) || [...week, ...year].find((group) => group.key === state.open));
  if (state.open && !opened) state.open = null;
  const at = new Map(), labels = [], boxes = [];
  const lineUp = narrow ? 24 : 0;
  const put = (group, row, y, two) => {
    row.later = told().find(({ project, job }) => project === row.tasks[0].project && job.state === 'waiting' && job.topic && job.topic === row.tasks[0].topic)?.job.goal;
    at.set(row.key, { y: y + lineUp, o: 1 });
    labels.push({ key: row.key, row, group, two });
    at.set(`label ${row.key}`, { y, o: 1 });
  };
  let height = 0, hidden = 0;
  if (opened) {
    const rows = groups.includes(opened) ? groups.find((group) => group === opened).rows : [], gap = rows.length > ROWS && !narrow ? 40 : 64;
    let y = 52;
    for (const row of rows.slice(0, state.all ? undefined : ROWS)) { put(opened, row, y, !isYear && gap === 64); y += gap + laneOf(row); }
    hidden = Math.max(0, rows.length - ROWS);
    height = y - gap + 52 + lineUp;
  } else if (isYear) {
    const gap = narrow ? 56 : 36;
    groups.slice(0, state.all ? undefined : YEARS).forEach((group, i) => { put(group, group.rows[0], 20 + i * gap, false); height = 20 + i * gap + 28 + lineUp; });
    hidden = Math.max(0, groups.length - YEARS);
  } else {
    const gap = narrow ? 56 : 32;
    for (const group of groups.slice(0, state.all ? undefined : PROJECTS)) {
      const rows = (group.by === 'agent' ? group.whole : group.rows).slice(0, ROWS);
      let y = 52;
      for (const row of rows) { put(group, row, height + y, false); y += gap + laneOf(row); }
      const tall = y - gap + 28 + lineUp;
      boxes.push({ key: group.key, group, tall });
      at.set(`box ${group.key}`, { y: height, o: 1 });
      height += tall + 24;
    }
    hidden = Math.max(0, groups.length - PROJECTS);
  }
  at.set('more', { y: height, o: hidden ? 1 : 0 });
  at.set('end', { y: height + (hidden ? 40 : 0), o: 1 });
  return { now, narrow, opened, at, labels, boxes, hidden, scales, empty: !groups.length };
}

const seen = { at: new Map(), labels: new Map(), boxes: new Map(), span: TODAY, end: null };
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
    for (const [kept, prefix] of [[seen.labels, 'label '], [seen.boxes, 'box ']]) for (const key of kept.keys()) if (!seen.at.has(prefix + key)) kept.delete(key);
  }
  draw();
  if (done < 1) frame = requestAnimationFrame(step);
}

/** Asked for thousands of times a frame, and only another size of the window changes it. */
let measured = 0;
const widthOf = () => measured;
const nowAt = (narrow) => (narrow ? NOW_AT_NARROW : NOW_AT);
const nowX = () => widthOf() * nowAt(scene.narrow);
function scaled(t, span = seen.span) {
  const i = Math.min(Math.floor(span), YEAR - 1);
  return mix(scene.scales[i](t), scene.scales[i + 1](t), span - i);
}
/** Where now is and how far along the end is, worked out once for each place the timeline is in. */
let origin = {};
function X(t) {
  if (origin.scene !== scene || origin.end !== seen.end || origin.span !== seen.span || origin.wide !== measured) origin = { scene, end: seen.end, span: seen.span, wide: measured, x: nowX(), along: scaled(seen.end) };
  return origin.x * (1 + scaled(t) - origin.along);
}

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

/** How far down a branch is: all the way once its two bends have room, and on its line where they have none. */
const depthOf = (task) => (task.branch ? LANE * clamp((Math.min(X(task.end), widthOf() + BEND) - X(task.start) - BEND * 2.5) / 8, 0, 1) : 0);

/** One icon where several would touch, with another behind it. A release says more than what went into it. */
function marksOf(row) {
  const rank = { ship: 2, drop: 1, done: 0 }, kept = [];
  const all = row.tasks.flatMap((task) => task.marks.map((mark) => ({ ...mark, task, x: X(mark.at), deep: mark.kind === 'drop' ? depthOf(task) : 0, with: [] })));
  for (const mark of all.sort((a, b) => rank[b.kind] - rank[a.kind] || b.at - a.at)) {
    if (mark.x < -8 || mark.x > widthOf() + 8) continue;
    const near = kept.find((other) => Math.abs(other.x - mark.x) < 26 && Math.abs(other.deep - mark.deep) < 12);
    if (near) near.with.push(mark); else kept.push(mark);
  }
  return kept;
}

function pathsOf(row, y) {
  const paths = [], wide = widthOf();
  const push = (d, span, agent, extra) => paths.push({ key: `${row.key} ${paths.length}`, d, span, agent, row, ...extra });
  const across = (from, to, agent, depth, rest, least = SHORTEST) => {
    const right = X(to), left = rest ? X(from) + 6 : Math.min(X(from), right - least);
    if (right < -60 || left > wide + 60 || (rest && right - left < 0)) return;
    push(`M${Math.max(left, -60)} ${y + depth}H${rest ? right - 3 : right}`, [from, to], agent, { rest });
  };
  for (const { from, to, agent, rest } of row.line) if (rest || to > from) across(from, to, agent, 0, rest); else if (!row.branches.some((task) => task.start === from || task.end === from)) across(from, to, agent, 0);
  for (const task of row.branches) {
    const depth = depthOf(task), own = [task.start, task.end], low = y + depth, start = X(task.start), end = X(task.end), comesBack = task.state === 'merged', k = depth / LANE;
    if (end < -60 || start > wide + 60) continue;
    const inner = start + BEND * k, outer = comesBack ? end - BEND * k : end;
    if (depth) push(`M${start} ${y}C${start + BEND / 2} ${y} ${start + BEND / 2} ${low} ${inner} ${low}`, own, task.agent);
    if (depth && comesBack) push(`M${outer} ${low}C${outer + BEND / 2} ${low} ${outer + BEND / 2} ${y} ${end} ${y}`, own, task.agent);
    const within = (x) => clamp(x, Math.max(inner, -60), Math.min(outer, wide + 60));
    task.parts.forEach(([from, to], i) => {
      const left = within(X(from)), right = within(Math.max(X(to), X(from) + 3));
      const before = i ? within(X(task.parts[i - 1][1])) : null;
      if (i && left - before > 8) push(`M${before + 6} ${low}H${left - 3}`, own, task.agent, { rest: true });
      if (right > left || i === 0) push(`M${left} ${low}H${Math.max(right, left + 1)}`, own, task.agent);
    });
    const last = within(X(task.parts.at(-1)[1]));
    if (outer - last > 8 && (task.state === 'open' || comesBack)) push(`M${last + 6} ${low}H${outer - 3}`, own, task.agent, { rest: true });
  }
  return paths;
}

/** What a row has where now is, on its line and on a branch: an agent at work, or a branch that waits. */
function headsOf(row) {
  if (row.year) return [];
  const heads = [];
  for (const branch of [false, true]) {
    const waiting = row.tasks.filter((task) => task.branch === branch && (task.live || task.state === 'open')), task = waiting.find((one) => one.live) || waiting[0];
    if (task) heads.push({ key: `${row.key} ${branch}`, row, task, depth: depthOf(task), text: waiting.some((one) => one.state === 'open') ? T.merge : '' });
  }
  if (row.later && !heads.some((head) => !head.depth)) heads.push({ key: `${row.key} later`, row, depth: 0, text: row.later });
  return heads;
}

const pen = document.createElement('canvas').getContext('2d'), widths = new Map();
function widthOfText(text) {
  if (!widths.size) pen.font = `12px ${getComputedStyle(document.body).fontFamily}`;
  if (!widths.has(text)) widths.set(text, Math.ceil(pen.measureText(text).width));
  return widths.get(text);
}
/** The names that fit over their own stretch of the line. The newest is already on the left. */
function namesOn(row) {
  if (scene.narrow || row.year) return [];
  const names = [], edge = Math.min(X(scene.now), widthOf()), until = new Map([[false, edge], [true, edge]]);
  for (const task of [...row.tasks].sort((a, b) => b.start - a.start)) {
    const depth = depthOf(task), lane = depth > LANE / 2, x = Math.max(X(task.start) + (lane ? BEND : 0), 0), wide = widthOfText(task.title);
    if (X(task.start) > widthOf()) continue;
    if (X(task.end) < 0) break;
    const room = lane ? Math.min(until.get(lane), X(task.end) - (task.state === 'merged' ? BEND : 0)) : until.get(lane);
    if (task !== row.tasks[0] && x + wide + 12 <= room && (!task.branch || lane)) names.push({ key: `name ${task.id}`, row, task, x, depth, text: task.title });
    until.set(lane, Math.min(until.get(lane), x));
  }
  return names;
}

function draw() {
  const nowLine = Math.min(X(scene.now), widthOf());
  const at = seen.at, rows = [...seen.labels.values()].map((label) => label.row).filter((row) => at.has(row.key));
  const lit = state.hover?.row ?? (scene.opened && state.row), dim = (row) => (lit && row.key !== lit ? 0.5 : 1);

  keep($('svg'), rows.flatMap((row) => pathsOf(row, at.get(row.key).y)), () => s('path', {}), (el, path) => {
    el.setAttribute('d', path.d);
    el.setAttribute('class', path.rest ? 'rest' : '');
    el.style.stroke = isUnder(...path.span) ? colorOf(path.agent) : 'var(--rest)';
    el.style.opacity = at.get(path.row.key).o * dim(path.row);
  });
  keep($('marks'), rows.flatMap((row) => marksOf(row).map((mark) => ({ ...mark, row, key: `${mark.task.id} ${mark.kind} ${mark.at}` }))), (mark) => h('div', { class: 'mark' }, icon(mark.kind, TONES[mark.kind])), (el, mark) => {
    const { y, o } = at.get(mark.row.key);
    el.className = `mark${mark.with.length && mark.kind !== 'ship' ? ' many' : ''}`;
    el.style.cssText = `left:${mark.x}px;top:${y + mark.deep}px;opacity:${o};color:${isUnder(mark.task.start, mark.task.end) ? TONES[mark.kind] : 'var(--rest)'}`;
    el.firstChild.style.cssText = `opacity:${dim(mark.row)}`;
  });
  keep($('titles'), rows.flatMap(namesOn), () => h('span'), (el, name) => {
    const { y, o } = at.get(name.row.key);
    el.textContent = name.text;
    el.style.cssText = `left:${name.x}px;top:${y + name.depth - (name.depth ? 21 : 27)}px;opacity:${o * dim(name.row) * (isUnder(name.task.start, name.task.end) ? 1 : ABSENT)}`;
  });
  const heads = rows.flatMap(headsOf);
  keep($('heads'), heads, () => h('div', {}, h('i'), h('b'), h('span', { class: 'cut' })), (el, { row, task, depth, text }) => {
    const { y, o } = at.get(row.key);
    el.className = !task ? 'later' : task.live ? 'live' : 'idle';
    el.style.cssText = `left:${nowLine}px;top:${y + depth}px;opacity:${o * dim(row) * roomFor(0)};--own:${task && isUnder(task.start, task.end) ? colorOf(task.agent) : 'var(--rest)'}`;
    el.children[1].hidden = !task || !text || scene.narrow;
    el.lastChild.style.cssText = `opacity:${roomFor(NEXT + 40)};max-width:${widthOf() - nowLine - NEXT - 8}px`;
    el.lastChild.textContent = roomFor(NEXT + 40) ? text : '';
  });

  keep($('boxes'), [...seen.boxes.values()], (box) => h('button', { class: 'box', 'data-key': box.key }, h('span', { class: 'name cut' })), (el, box) => {
    const { y, o } = at.get(`box ${box.key}`);
    el.style.cssText = `top:${y}px;height:${box.tall}px;opacity:${o}`;
    el.firstChild.style.opacity = isThere(box.group.project) ? 1 : ABSENT;
    el.firstChild.textContent = box.group.project?.name || nameOf(box.group.agent);
    el.inert = !scene.at.has(`box ${box.key}`);
  });
  keep($('names'), [...seen.labels.values()], (label) => h('button', { class: 'row', 'data-key': label.key }), (el, label) => {
    const { y, o } = at.get(`label ${label.key}`), { row } = label, [task] = row.tasks;
    el.style.cssText = `top:${y}px;opacity:${o * dim(row) * (isThere(task.project) ? 1 : ABSENT)}`;
    el.className = `row${row.tasks.some((one) => one.live) && !row.year ? ' live' : ''}${row.year ? ' year' : ''}`;
    el.inert = !scene.at.has(`label ${label.key}`);
    el.setAttribute('aria-pressed', String(Boolean(scene.opened) && state.row === label.key));
    const text = labelOf(label), sign = JSON.stringify([task.agent, text]);
    if (el.sign === sign) return;
    el.sign = sign;
    el.replaceChildren(h('span', { class: 'who' }, text.logo && logo(task.agent), h('span', { class: 'cut' }, text.who)),
      h('span', { class: 'what' }, h('span', { class: 'title' }, h('span', { class: 'cut' }, text.title)), text.more && h('small', {}, text.more)));
    el.title = row.year ? '' : task.title;
  });
  $('now').style.cssText = `left:${nowLine}px;opacity:${roomFor(0)}`;
  $('head').hidden = !state.head || state.span === YEAR;
  if (state.head) $('head').style.cssText = `left:${X(state.head)}px;opacity:${isSeen(X(state.head)) ? 1 : 0}`;
  $('time').classList.toggle('year', state.span === YEAR);
  $('area').style.height = `${at.get('end').y}px`;
  $('more').style.cssText = `top:${at.get('more').y}px;opacity:${at.get('more').o}`;
  axis(heads.some((head) => head.text && scene.at.has(head.row.key)));
}

const canMove = () => state.span !== YEAR;
/** With the upright line in place, only what it crosses keeps its colour, and a project not yet begun is faint. */
const isPointing = () => state.head && state.span !== YEAR;
const isUnder = (from, to) => !isPointing() || (from <= state.head && state.head <= to);
const isThere = (project) => !isPointing() || !project || project.work.hours.some(([hour]) => hour * HOUR <= state.head);
const isSeen = (x) => x >= -1 && x <= widthOf() + 1;
function labelOf({ row, group, two }) {
  const [task] = row.tasks;
  if (row.year) {
    const title = row.since ? T.since(monthDay(row.since)) : T.until(monthDay(row.last));
    if (scene.opened) return { logo: true, who: nameOf(task.agent), title };
    return { logo: group.by === 'agent', who: group.project?.name || nameOf(group.agent), title };
  }
  const byAgent = group.by === 'agent';
  const label = { logo: !byAgent, who: byAgent && !scene.opened ? task.project.name : task.topic || nameOf(task.agent), title: task.title };
  if (two) label.more = [T.tasks(row.tasks.length), own(T.work, task.state)].filter(Boolean).join(', ');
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
    return weeks.map(({ week: [at, title, n] }) => ({ key: `week ${at}`, at, time: monthDay(at), agent: group.rows[0].tasks[0].agent, plain: true, text: title + (n > 1 ? T.others(n - 1) : '') }));
  }
  const row = state.row && group.rows.find((some) => some.key === state.row), of = row && new Set(row.tasks.map((task) => task.id));
  const entries = [];
  for (const project of D.projects) {
    if (group.project && project !== group.project) continue;
    const name = group.project ? null : project.name;
    const mine = (agent, id) => (group.project || agent === group.agent) && (!of || of.has(id));
    project.work?.log.forEach((entry, i) => {
      const { agent } = entry;
      if (mine(agent, `${project.folder}|${entry.task}`)) entries.push({ key: `${project.folder} ${i} ${entry.at}`, at: entry.at, agent, name, icon: { merged: 'done', dropped: 'drop' }[entry.state], text: entry.title });
    });
    (project.work?.releases || []).forEach((release) => {
      const task = project.work.tasks[release.task];
      if (task && mine(task.agent, `${project.folder}|${release.task}`)) entries.push({ key: `${project.folder} ${release.name}`, at: release.at, agent: task.agent, name, icon: 'ship', text: T.release(release.name) });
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

const NOTES = 5;
/** What was learned in the project that is open, in the log's own shape. */
function notes() {
  const project = scene.opened?.project, some = project && !state.settings && state.span !== YEAR ? [...project.told.notes].sort((a, b) => b.at - a.at) : [];
  $('notes').hidden = !some.length;
  $('notes-name').textContent = T.learned;
  keep($('lessons'), some.slice(0, state.learned ? undefined : NOTES).map((note) => ({ key: note.id, note })), () => h('div', { class: 'entry' }), (el, { note }) => {
    const sign = JSON.stringify([note, isToday(note.at)]);
    if (el.sign === sign) return;
    el.sign = sign;
    el.replaceChildren(h('span', { class: 'when' }, when(note.at)), h('span', { class: 'who' }, logo(note.agent), h('span', { class: 'cut' }, note.person || nameOf(note.agent))),
      h('span', { class: 'what' }, h('span', { class: 'kind' }, own(T.kinds, note.kind) || ''), h('span', { class: 'text whole' }, note.text)));
  });
  $('notes-rest').hidden = some.length <= NOTES;
  $('notes-rest').textContent = state.learned ? T.less : T.more(some.length - NOTES);
}

const since = (t) => (scene.now - t < MINUTE ? T.justNow : T.ago(...(([size, unit]) => [Math.floor((scene.now - t) / size), unit])(scene.now - t >= DAY ? [DAY, 'day'] : scene.now - t >= HOUR ? [HOUR, 'hour'] : [MINUTE, 'minute'])));
/** What the next agent would be handed: the files, how the last test went, and how the last answer began. */
const cardOf = (job) => h('span', { class: 'card' }, job.blocked && h('span', {}, job.blocked), job.files.length > 0 && h('span', { class: 'files' }, job.files.join('\n')),
  job.handoff?.test && h('span', {}, h('code', {}, job.handoff.test.command), ` ${job.handoff.test.passed ? T.passed : T.failed}`), job.handoff?.said && h('span', {}, job.handoff.said));
/** The same columns as the timeline below, so the two read as one table. */
function going() {
  const all = state.settings ? [] : jobs();
  $('going').hidden = !all.length;
  keep($('jobs'), all.slice(0, state.busy ? undefined : JOBS).map((one) => ({ ...one, key: `${one.project.folder} ${one.job.id}` })), ({ key }) => h('button', { class: 'job', 'data-key': key }), (el, { key, project, job }) => {
    el.style.opacity = scene.opened?.project && scene.opened.project !== project ? ABSENT : '';
    const isOpen = unfolded.has(key), sign = JSON.stringify([job, isOpen, job.state === 'waiting' || since(job.at)]);
    if (el.sign === sign) return;
    el.sign = sign;
    const [first] = job.files, word = isBlocked(job) ? 'blocked' : job.state;
    el.setAttribute('aria-expanded', String(isOpen));
    el.className = `job ${word}`;
    el.style.setProperty('--own', colorOf(job.agent));
    el.replaceChildren(h('span', { class: 'who' }, logo(job.agent), h('span', { class: 'cut' }, job.person || project.name)), h('span', { class: `goal${isOpen ? '' : ' cut'}` }, job.goal || job.topic),
      h('span', { class: 'stage' }, h('i'), T.stages[word]), isOpen ? cardOf(job) : h('span', { class: 'held cut' }, first ? first.split('/').at(-1) + (job.files.length > 1 ? T.others(job.files.length - 1) : '') : job.blocked), h('span', { class: 'ago' }, job.state === 'waiting' ? '' : since(job.at)));
  });
  $('jobs-rest').hidden = all.length <= JOBS;
  $('jobs-rest').textContent = state.busy ? T.less : T.more(all.length - JOBS);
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
  going();
  notes();
  $('time').hidden = state.settings || !D.projects.length;
  $('settings').hidden = !state.settings;
  if (state.settings) return panel();
  measured = $('axis').clientWidth;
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
  for (const label of scene.labels) {
    const { row } = label, far = y - seen.at.get(row.key).y;
    if (far < -14 || far > LANE + 14) continue;
    const mark = marksOf(row).find((one) => Math.abs(one.x - x) <= 13 && Math.abs(one.deep - far) <= 14);
    if (mark) return { row: row.key, x: mark.x, y, task: mark.task, text: wordsFor(mark), time: when(mark.at) };
    const near = row.tasks.filter((task) => Math.abs(depthOf(task) - far) <= 12 && x >= X(task.start) - 4 && x <= Math.max(X(task.end), X(task.start) + SHORTEST) + 6);
    const task = near.find((one) => one.parts.some(([from, to]) => x >= X(from) - 3 && x <= X(to) + 3)) || near[0];
    if (task) {
      const found = task.parts.findIndex(([, to]) => x <= X(to) + 3), i = found < 0 && task.end === task.last ? task.parts.length - 1 : found, part = task.parts[i];
      if (part && x >= X(part[0]) - 4) return { row: row.key, x, y, task, year: row.year, text: row.year ? labelText(row) : task.title, time: row.year ? '' : part[1] === scene.now ? T.since(when(part[0])) : range(...part) };
      const from = (part ? task.parts[i - 1] : task.parts.at(-1))[1], to = part ? part[0] : task.end;
      return { row: row.key, x, y, task, year: row.year, text: row.year ? restFor(to - from) : `${task.title}\n${restFor(to - from)}`, time: row.year ? `${monthDay(from)}–${monthDay(to)}` : part ? range(from, to) : T.since(when(from)) };
    }
    const gap = Math.abs(far) <= 12 && row.line.find((one) => one.rest && x >= X(one.from) && x <= X(one.to));
    if (gap) return { row: row.key, x, y, task: row.tasks[0], text: restFor(gap.to - gap.from), time: range(gap.from, gap.to) };
  }
  return null;
}
const labelText = (row) => (row.since ? T.since(monthDay(row.since)) : `${monthDay(row.start)}–${monthDay(row.last)}`);
const MANY = 6;
function wordsFor(mark) {
  const say = ({ kind, text, why }) => (kind === 'ship' ? T.release(text) : [text, kind === 'done' ? T.work.merged : T.work.dropped].join(' ') + (why ? `\n${why}` : ''));
  const more = mark.with.length + 1 - MANY;
  return [mark, ...mark.with].slice(0, MANY).map(say).join('\n') + (more > 0 ? `\n${T.more(more)}` : '');
}
function hover(found) {
  const same = found?.row === state.hover?.row;
  state.hover = found;
  $('tip').hidden = !found?.text;
  if (found?.text) {
    const { task } = found, name = state.by === 'agent' || found.year ? task.project?.name || nameOf(task.agent) : nameOf(task.agent);
    $('tip').replaceChildren(h('span', { class: 'who' }, logo(task.agent), name), h('span', {}, found.text), ...(found.time ? [h('small', {}, found.time)] : []));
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
$('jobs').onclick = ({ target }) => {
  const key = target.closest('.job')?.dataset.key;
  if (!key || String(getSelection())) return;
  if (!unfolded.delete(key)) unfolded.add(key);
  going();
};
$('jobs-rest').onclick = () => choose({ busy: !state.busy }, 0);
$('notes-rest').onclick = () => choose({ learned: !state.learned }, 0);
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
