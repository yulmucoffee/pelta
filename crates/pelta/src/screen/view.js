const AGENTS = {
  claude: ['Claude Code', '#d97757'],
  codex: ['Codex', 'light-dark(#3941ff,#6681ff)'],
  grok: ['Grok', 'light-dark(#3f3f46,#d4d4d8)'],
  opencode: ['OpenCode', 'light-dark(#6b6660,#b7b1ac)'],
  antigravity: ['Antigravity', 'light-dark(#179f94,#2fa896)'],
};
/** A model of its person's own choice goes by its own name, beside the logo of the agent it runs in. */
const nameOf = (agent, model) => model || (agent ? own(AGENTS, agent)?.[0] || agent : T.me);
/** A line has the colour of its agent, or of its person where several share. I am the one in ink. */
const PEOPLE = ['light-dark(#8347d8,#a97bf0)', 'light-dark(#0a86b8,#3fb2df)', 'light-dark(#c23f86,#e573ad)', 'light-dark(#8a6d00,#c9a62b)'];
const mates = () => [...new Set(D.projects.flatMap((project) => project.told.mates.map((mate) => mate.name)))].sort();
/** A name that came from another computer than before may be someone else, so it says so. */
const called = (person) => {
  const mate = D.projects.flatMap((project) => project.told.mates).find((one) => one.name === person);
  return mate && mate.known !== person ? T.elsewhere(mate.known) : person;
};
const isTogether = () => state.together && mates().length > 0;
const ownerOf = (task) => (isTogether() ? task.tone : task.model ? `${task.agent} ${task.model}` : task.agent);
const nameOfOwner = (owner) => nameOf(...(owner || '').split(/ (.*)/));
const colorOf = (tone) => {
  if (!tone?.startsWith('person ')) return own(AGENTS, tone || '')?.[1] || 'light-dark(#8a8a8a,#8f8f8f)';
  return tone === 'person ' ? 'var(--ink)' : PEOPLE[mates().indexOf(tone.slice(7)) % PEOPLE.length];
};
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
const PROJECTS = 5, ROWS = 7, YEARS = 12, ENTRIES = 8;
/** How far under its line a branch runs, and the room its two bends take. */
const LANE = 28, BEND = 32;
/** How long the timeline has to be still before what it shows is settled. */
const STILL = 160;
/** How near an edge the upright line begins to take the timeline along. */
const EDGE = 16;
const ABSENT = 0.35;
const HOME = { open: null, row: null, settings: false };

const $ = (id) => document.getElementById(id);
/** `end` is the time that stands where now does while the timeline has not been moved. `head` is the time the upright line was put on. `near` is the span before the year, which has no other time to show. */
const state = { ...HOME, span: TODAY, near: TODAY, end: null, head: null, by: 'project', together: true, who: null, all: false, whole: false, learned: false, hover: null };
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
const face = (person) => h('span', { class: 'face', style: `--own:${colorOf(`person ${person}`)}`, 'aria-hidden': 'true' }, [...person][0]);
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

const isKept = (job) => job.state === 'later' || job.state === 'waiting';
const isBlocked = (job) => Boolean(job.blocked) && (job.state === 'working' || job.state === 'yours');
/** Its pull request was closed or went in, which the agent's own records do not say. */
const isOver = (project, job) => Boolean(project.work?.tasks.some((task) => task.of === job.id && task.state !== 'open'));

/** What waits for the person comes first: what an agent is stuck on, then what is theirs to look at. */
function headline() {
  const recent = weekFrom(Date.now() / 1000), mine = D.projects.flatMap((project) => project.told.work.map((job) => ({ project, job }))).filter(({ project, job }) => job.at >= recent && !isOver(project, job)).sort((a, b) => b.job.at - a.job.at);
  const first = mine.find(({ job }) => isBlocked(job)) || mine.find(({ job }) => job.state === 'yours' && job.files.length > 0);
  if (first) return { of: first.project.name, say: isBlocked(first.job) ? T.stuck : T.turn, sub: first.job.blocked || first.job.goal };
  if (D.projects.length) return { say: T.clear };
  return { say: T.connected, sub: T.first };
}

const endNow = (now) => (state.span === YEAR ? now : state.end ?? now);

/** Where each thing belongs now. What moves there and how is `move`'s part. */
function place() {
  const now = Date.now() / 1000, narrow = matchMedia('(max-width: 760px)').matches;
  const week = groupsOf(D.projects, state.by, now), year = yearsOf(D.projects, state.by, now), isYear = state.span === YEAR;
  const scales = scalesOf(now, D.projects), scale = scales[state.span], left = scale(endNow(now)) - 1, right = left + 1 / nowAt(narrow);
  // What is older than a week has a place only while it is in view.
  const isNear = (task) => task.end >= weekFrom(now) || (scale(task.end) > left && scale(task.start) < right), has = (row) => row.tasks.some(isNear);
  const laneOf = (row) => (isYear ? 0 : LANE * Math.max(0, ...row.branches.filter(isNear).map((task) => task.lane)));
  const groups = (isYear ? year : week.map((group) => ({ ...group, rows: group.rows.filter(has), whole: group.whole.filter(has) }))).filter((group) => group.rows.length);
  // The year is drawn from commits, which name the agent and not its model.
  const agent = isYear && state.by === 'agent' && state.open?.split(' ')[0];
  const opened = state.open && (groups.find((group) => group.key === state.open) || (agent && groups.find((group) => group.key === agent)) || [...week, ...year].find((group) => group.key === state.open));
  if (state.open && !opened) state.open = null;
  const at = new Map(), labels = [], boxes = [];
  const lineUp = narrow ? 24 : 0;
  const put = (group, row, y, two) => {
    row.later = row.tasks[0].project?.told.work.find((job) => job.after && isKept(job) && row.tasks.some((task) => task.of === job.after))?.goal;
    at.set(row.key, { y: y + lineUp, o: 1 });
    labels.push({ key: row.key, row, group, two });
    at.set(`label ${row.key}`, { y, o: 1 });
  };
  let height = 0, hidden = 0;
  if (opened) {
    const rows = groups.includes(opened) ? groups.find((group) => group === opened).rows : [], gap = rows.length > ROWS && !narrow ? 40 : 64;
    let y = 52;
    const shown = state.all ? rows : fitting(rows);
    for (const row of shown) { put(opened, row, y, !isYear && gap === 64); y += gap + laneOf(row); }
    hidden = rows.length - fitting(rows).length;
    height = y - gap + 52 + lineUp;
  } else if (isYear) {
    const gap = narrow ? 56 : 36;
    groups.slice(0, state.all ? undefined : YEARS).forEach((group, i) => { put(group, group.rows[0], 20 + i * gap, false); height = 20 + i * gap + 28 + lineUp; });
    hidden = Math.max(0, groups.length - YEARS);
  } else {
    const gap = narrow ? 56 : 32;
    for (const group of groups.slice(0, state.all ? undefined : PROJECTS)) {
      const rows = fitting(group.by === 'agent' ? group.whole : group.rows);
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

/** How far down a branch is: all the way once its two bends have room, and on its line where they have none. A teammate's always is. */
const depthOf = (task) => (!task.branch ? 0 : task.apart ? LANE * task.lane : LANE * clamp((Math.min(X(task.end), widthOf() + BEND) - X(task.start) - BEND * 2.5) / 8, 0, 1));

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
  const push = (d, span, tone, extra) => paths.push({ key: `${row.key} ${paths.length}`, d, span, tone, row, ...extra });
  const across = (from, to, tone, depth, rest, least = SHORTEST) => {
    const right = X(to), left = rest ? X(from) + 6 : Math.min(X(from), right - least);
    if (right < -60 || left > wide + 60 || (rest && right - left < 0)) return;
    push(`M${Math.max(left, -60)} ${y + depth}H${rest ? right - 3 : right}`, [from, to], tone, { rest });
  };
  for (const { from, to, tone, rest } of row.line) if (rest || to > from) across(from, to, tone, 0, rest); else if (!row.branches.some((task) => task.start === from || task.end === from)) across(from, to, tone, 0);
  for (const task of row.branches) {
    const depth = depthOf(task), own = [task.start, task.end], low = y + depth, start = X(task.start), end = X(task.end), comesBack = task.state === 'merged', k = task.apart ? clamp((end - start) / BEND / 2.5, 0, 1) : depth / LANE;
    if (end < -60 || start > wide + 60) continue;
    const inner = start + BEND * k, outer = comesBack ? end - BEND * k : end;
    if (depth) push(`M${start} ${y}C${(start + inner) / 2} ${y} ${(start + inner) / 2} ${low} ${inner} ${low}`, own, task.tone);
    if (depth && comesBack) push(`M${outer} ${low}C${(outer + end) / 2} ${low} ${(outer + end) / 2} ${y} ${end} ${y}`, own, task.tone);
    const within = (x) => clamp(x, Math.max(inner, -60), Math.min(outer, wide + 60));
    task.parts.forEach(([from, to], i) => {
      const left = within(X(from)), right = within(Math.max(X(to), X(from) + 3));
      const before = i ? within(X(task.parts[i - 1][1])) : null;
      if (i && left - before > 8) push(`M${before + 6} ${low}H${left - 3}`, own, task.tone, { rest: true });
      if (right > left || i === 0) push(`M${left} ${low}H${Math.max(right, left + 1)}`, own, task.tone);
    });
    const last = within(X(task.parts.at(-1)[1]));
    if (outer - last > 8 && (task.state === 'open' || comesBack)) push(`M${last + 6} ${low}H${outer - 3}`, own, task.tone, { rest: true });
  }
  return paths;
}

/** The first rows, but never without one that something waits on: a row at rest gives way to it. */
function fitting(rows) {
  const waits = new Set(rows.filter((row) => headsOf(row).length));
  let room = ROWS - waits.size;
  return rows.filter((row) => waits.has(row) || room-- > 0);
}

/** What a task waits for: the person, or something its agent is stuck on, or else to be merged. */
const waitOf = ({ job, state, person }) => (job && isBlocked(job) ? 'blocked' : job?.state === 'yours' && !person ? 'yours' : state === 'open' ? 'merge' : null);
/** What a row has where now is, on its line and on a branch: an agent at work, or work that waits. */
function headsOf(row) {
  if (row.year) return [];
  const heads = [], rank = (task) => (waitOf(task) === 'blocked' ? 0 : task.live ? 1 : 2);
  // A branch without room for its bends is on its line, and only one word fits there.
  for (const task of row.tasks.filter((one) => one.live || one.state === 'open').sort((a, b) => rank(a) - rank(b))) {
    const depth = depthOf(task);
    if (!heads.some((head) => Math.abs(head.depth - depth) < 12)) heads.push({ key: `${row.key} ${task.branch ? task.lane : 0}`, row, task, depth, wait: waitOf(task) });
  }
  if (row.later && !heads.some((head) => !head.depth)) heads.push({ key: `${row.key} later`, row, depth: 0, wait: 'later' });
  return heads;
}

function draw() {
  const nowLine = Math.min(X(scene.now), widthOf());
  const at = seen.at, rows = [...seen.labels.values()].map((label) => label.row).filter((row) => at.has(row.key));
  const lit = state.hover?.row ?? (scene.opened && state.row), dim = (row) => (lit && row.key !== lit ? 0.5 : 1);
  // With a person chosen, only what is theirs keeps its colour.
  const isOf = (tone) => !state.who || !isTogether() || tone === `person ${state.who}`, has = (row) => (row.tasks.some((task) => isOf(task.tone)) ? 1 : ABSENT);

  keep($('svg'), rows.flatMap((row) => pathsOf(row, at.get(row.key).y)), () => s('path', {}), (el, path) => {
    el.setAttribute('d', path.d);
    el.setAttribute('class', [path.rest && 'rest', path.tone === 'person ' && 'mine'].filter(Boolean).join(' '));
    el.style.stroke = isUnder(...path.span) && isOf(path.tone) ? colorOf(path.tone) : 'var(--rest)';
    el.style.opacity = at.get(path.row.key).o * dim(path.row);
  });
  keep($('marks'), rows.flatMap((row) => marksOf(row).map((mark) => ({ ...mark, row, key: `${mark.task.id} ${mark.kind} ${mark.at}` }))), (mark) => h('div', { class: 'mark' }, icon(mark.kind, TONES[mark.kind])), (el, mark) => {
    const { y, o } = at.get(mark.row.key);
    el.className = `mark${mark.with.length && mark.kind !== 'ship' ? ' many' : ''}`;
    el.style.cssText = `left:${mark.x}px;top:${y + mark.deep}px;opacity:${o};color:${isUnder(mark.task.start, mark.task.end) && isOf(mark.task.tone) ? TONES[mark.kind] : 'var(--rest)'}`;
    el.firstChild.style.cssText = `opacity:${dim(mark.row)}`;
  });
  const heads = rows.flatMap(headsOf);
  keep($('heads'), heads, () => h('div', {}, h('i'), h('b'), h('button', { class: 'cut', tabindex: -1 })), (el, { row, task, depth, wait }) => {
    const { y, o } = at.get(row.key);
    el.className = !task ? 'later' : task.live ? 'live' : 'idle';
    el.style.cssText = `left:${nowLine}px;top:${y + depth}px;opacity:${o * dim(row) * roomFor(0)};--own:${task && isUnder(task.start, task.end) && isOf(task.tone) ? colorOf(task.tone) : 'var(--rest)'}`;
    el.children[1].hidden = !task || !wait || scene.narrow;
    el.lastChild.style.cssText = `opacity:${roomFor(NEXT + 40) * (!task || isOf(task.tone) ? 1 : ABSENT)};max-width:${widthOf() - nowLine - NEXT - 8}px`;
    el.lastChild.className = `cut ${wait}`;
    el.lastChild.dataset.row = row.key;
    el.lastChild.dataset.task = task?.id ?? '';
    el.lastChild.hidden = !wait || !roomFor(NEXT + 40);
    el.lastChild.replaceChildren(...[task?.person && state.by !== 'agent' && face(task.person), wait === 'later' ? row.later : own(T.waits, wait)].filter(Boolean));
  });

  keep($('boxes'), [...seen.boxes.values()], (box) => h('button', { class: 'box', 'data-key': box.key }, h('span', { class: 'name cut' })), (el, box) => {
    const { y, o } = at.get(`box ${box.key}`);
    el.style.cssText = `top:${y}px;height:${box.tall}px;opacity:${o}`;
    el.firstChild.style.opacity = isThere(box.group.project) ? 1 : ABSENT;
    el.firstChild.textContent = titleOf(box.group);
    el.inert = !scene.at.has(`box ${box.key}`);
  });
  keep($('names'), [...seen.labels.values()], (label) => h('button', { class: 'row', 'data-key': label.key }), (el, label) => {
    const { y, o } = at.get(`label ${label.key}`), { row } = label, task = chief(row);
    el.style.cssText = `top:${y}px;opacity:${o * dim(row) * has(row) * (isThere(task.project) ? 1 : ABSENT)}`;
    el.className = `row${row.tasks.some((one) => one.live) && !row.year ? ' live' : ''}${row.year ? ' year' : ''}`;
    el.inert = !scene.at.has(`label ${label.key}`);
    el.setAttribute('aria-pressed', String(Boolean(scene.opened) && state.row === label.key));
    const text = labelOf(label), sign = JSON.stringify([task.agent, text]);
    if (el.sign === sign) return;
    el.sign = sign;
    el.replaceChildren(h('span', { class: 'who' }, text.logo && logo(task.agent), h('span', { class: 'cut' }, text.who), text.faces?.length > 0 && h('span', { class: 'faces' }, ...text.faces.map(face))),
      h('span', { class: 'what' }, h('span', { class: 'title' }, h('span', { class: 'cut' }, text.title), text.wait && h('span', { class: text.wait }, T.waits[text.wait])), text.more && h('small', {}, text.more)));
    el.title = row.year ? '' : task.title;
  });
  $('now').style.cssText = `left:${nowLine}px;opacity:${roomFor(0)}`;
  $('head').hidden = !state.head || state.span === YEAR;
  if (state.head) $('head').style.cssText = `left:${X(state.head)}px;opacity:${isSeen(X(state.head)) ? 1 : 0}`;
  $('time').classList.toggle('year', state.span === YEAR);
  $('area').style.height = `${at.get('end').y}px`;
  $('more').style.cssText = `top:${at.get('more').y}px;opacity:${at.get('more').o}`;
  axis(heads.some((head) => head.wait && scene.at.has(head.row.key)));
}

const canMove = () => state.span !== YEAR;
/** With the upright line in place, only what it crosses keeps its colour, and a project not yet begun is faint. */
const isPointing = () => state.head && state.span !== YEAR;
const isUnder = (from, to) => !isPointing() || (from <= state.head && state.head <= to);
const isThere = (project) => !isPointing() || !project || project.work.hours.some(([hour]) => hour * HOUR <= state.head);
const isSeen = (x) => x >= -1 && x <= widthOf() + 1;
/** Which task a row is called by: mine that is under way, or else the newest. */
const chief = (row) => row.tasks.find((task) => !task.person && (task.live || task.state === 'open')) || row.tasks[0];
const titleOf = (group) => group.project?.name || (isTogether() ? called(group.owner.slice(7)) || T.me : nameOfOwner(group.owner));
function labelOf({ row, group, two }) {
  const task = chief(row);
  if (row.year) {
    const title = row.since ? T.since(monthDay(row.since)) : T.until(monthDay(row.last));
    if (scene.opened) return { logo: true, who: nameOf(task.agent), title };
    return { logo: group.by === 'agent', who: titleOf(group), title };
  }
  const byAgent = group.by === 'agent';
  const label = { logo: !byAgent, who: byAgent && !scene.opened ? task.project.name : task.topic || nameOf(task.agent, task.model), title: task.title };
  if (isTogether() && !byAgent) label.faces = [...new Set(row.tasks.filter((one) => one.person && one.end >= weekFrom(scene.now)).map((one) => one.person))];
  // A phone has no room after now.
  if (scene.narrow) label.wait = headsOf(row).filter((head) => head.task && head.task.person === task.person).map((head) => head.wait).find((wait) => wait === 'blocked' || wait === 'yours');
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
    const mine = (task, id) => (group.project ? isTogether() || !task.person : ownerOf(task) === group.owner) && (!of || of.has(id));
    project.work?.log.forEach((entry, i) => {
      const task = project.work.tasks[entry.task];
      if (mine(task, `${project.folder}|${entry.task}`)) entries.push({ key: `${project.folder} ${i} ${entry.at}`, at: entry.at, agent: entry.agent, model: entry.agent && task.model, person: task.person, name, icon: { merged: 'done', dropped: 'drop' }[entry.state], text: entry.title });
    });
    (project.work?.releases || []).forEach((release) => {
      const task = project.work.tasks[release.task];
      if (task && mine(task, `${project.folder}|${release.task}`)) entries.push({ key: `${project.folder} ${release.name}`, at: release.at, agent: task.agent, model: task.model, person: task.person, name, icon: 'ship', text: T.release(release.name) });
    });
  }
  return entries.sort((a, b) => b.at - a.at);
}

/** Who did it: a teammate by name, and my agents by theirs. */
const byline = ({ agent, model, person }) => (person ? [face(person), h('span', { class: 'cut' }, called(person))] : [logo(agent), h('span', { class: 'cut' }, nameOf(agent, model))]);
const unfolded = new Set();
function log() {
  const group = scene.opened, entries = group && !state.settings ? logOf(group) : [];
  $('log').hidden = !entries.length;
  $('log-name').textContent = T.log;
  keep($('entries'), state.whole ? entries : entries.slice(0, ENTRIES), (entry) => h('button', { class: 'entry', 'data-key': entry.key }), (el, entry) => {
    const sign = JSON.stringify([entry, isToday(entry.at)]);
    if (el.sign === sign) return;
    el.sign = sign;
    const who = entry.name ? [h('span', { class: 'cut' }, entry.name)] : byline(entry);
    el.replaceChildren(h('span', { class: 'when' }, entry.time || when(entry.at)), h('span', { class: 'who' }, ...who),
      h('span', { class: 'what' }, entry.icon ? icon(entry.icon, TONES[entry.icon]) : !entry.plain && h('i', { class: 'bullet' }), h('span', { class: `text${unfolded.has(entry.key) ? ' whole' : ''}` }, entry.text)));
  });
  $('rest').hidden = entries.length <= ENTRIES;
  $('rest').textContent = state.whole ? T.less : T.more(entries.length - ENTRIES);
}

const NOTES = 5;
/** What was learned in the project that is open, in the log's own shape. */
function notes() {
  const project = scene.opened?.project, some = project && !state.settings && state.span !== YEAR ? [...project.told.notes, ...(isTogether() ? project.told.mates.flatMap((mate) => mate.notes.map((note) => ({ ...note, person: mate.name }))) : [])].sort((a, b) => b.at - a.at) : [];
  $('notes').hidden = !some.length;
  $('notes-name').textContent = T.learned;
  keep($('lessons'), some.slice(0, state.learned ? undefined : NOTES).map((note) => ({ key: note.id, note })), () => h('div', { class: 'entry' }), (el, { note }) => {
    const sign = JSON.stringify([note, isToday(note.at)]);
    if (el.sign === sign) return;
    el.sign = sign;
    el.replaceChildren(h('span', { class: 'when' }, when(note.at)), h('span', { class: 'who' }, ...byline(note)),
      h('span', { class: 'what' }, h('span', { class: 'kind' }, own(T.kinds, note.kind) || ''), h('span', { class: 'text whole' }, note.line)));
  });
  $('notes-rest').hidden = some.length <= NOTES;
  $('notes-rest').textContent = state.learned ? T.less : T.more(some.length - NOTES);
}

/** What the next agent would be handed of the work on the chosen line: its files, how the last test went, and how the last answer began. */
function handoff() {
  const row = !state.settings && scene.opened?.rows.find((one) => one.key === state.row), jobs = row ? row.tasks.filter((task) => task.job).map((task) => ({ ...task.job, person: task.person })).filter((job) => (job.state === 'working' || job.state === 'yours')) : [];
  $('handoff').hidden = !jobs.length;
  keep($('handoff'), jobs.map((job) => ({ key: job.id, job })), () => h('div', {}), (el, { job }) => {
    const sign = JSON.stringify(job);
    if (el.sign === sign) return;
    el.sign = sign;
    el.replaceChildren(h('h2', {}, job.person && face(job.person), job.goal), ...[job.blocked && h('p', { class: 'blocked' }, job.blocked), job.files.length > 0 && h('p', {}, job.files.join('\n')),
      job.check && h('p', {}, h('code', {}, job.check.command), ` ${job.check.passed ? T.passed : T.failed}`), job.said && h('p', {}, job.said)].filter(Boolean));
  });
}

function header() {
  const top = state.settings ? { say: T.settings } : scene.opened ? { say: titleOf(scene.opened) } : headline();
  $('say').replaceChildren(...[top.of && h('span', {}, top.of), top.say].filter(Boolean));
  $('sub').hidden = !top.sub;
  $('sub').textContent = $('sub').title = top.sub || '';
  $('back').hidden = !state.settings && !scene.opened;
  $('gear').style.visibility = state.settings ? 'hidden' : '';
  $('bys').style.visibility = scene.opened ? 'hidden' : '';
  document.querySelector('.tabs').style.visibility = state.settings ? 'hidden' : '';
  const some = scene.opened?.project ? scene.opened.project.told.mates.map((mate) => mate.name) : mates();
  $('team').hidden = !some.length;
  $('together').setAttribute('aria-checked', String(state.together));
  $('together').textContent = T.together;
  keep($('mates'), state.together ? some.map((name) => ({ key: name })) : [], ({ key }) => h('button', { 'data-key': key, title: called(key), 'aria-label': called(key) }, face(key)), (el, { key }) => el.setAttribute('aria-pressed', String(key === state.who)));
  $('mates').classList.toggle('one', Boolean(state.who));
  keep($('bys'), ['project', 'agent'].map((key) => ({ key, name: T.by[key === 'agent' && isTogether() ? 'person' : key] })), ({ key, name }) => h('button', { 'data-key': key, 'data-name': name }, name), (el, { key, name }) => { el.textContent = el.dataset.name = name; el.setAttribute('aria-pressed', String(key === state.by)); });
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
  handoff();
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
    if (far < -14 || far > LANE * Math.max(1, ...row.branches.map((task) => task.lane)) + 14) continue;
    const mark = marksOf(row).find((one) => Math.abs(one.x - x) <= 13 && Math.abs(one.deep - far) <= 14);
    if (mark) return { row: row.key, x: mark.x, y, task: mark.task, text: wordsFor(mark), time: when(mark.at) };
    const head = x > X(scene.now) + 6 && headsOf(row).find((one) => one.task && Math.abs(one.depth - far) <= 14);
    if (head) return { row: row.key, x, y, task: head.task, text: [head.task.title, head.wait === 'blocked' && head.task.job.blocked].filter(Boolean).join('\n'), time: T.since(when(head.task.start)) };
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
    const { task } = found, name = state.by === 'agent' || found.year ? task.project?.name || nameOf(task.agent) : called(task.person) || nameOf(task.agent, task.model);
    $('tip').replaceChildren(h('span', { class: 'who' }, task.person && face(task.person), logo(task.agent), name), h('span', { class: 'text' }, found.text), ...(found.time ? [h('small', {}, found.time)] : []));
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
  choose({ ...HOME, ...place, all: false, whole: false });
}

$('gear').append(icon('gear'));
$('gear').setAttribute('aria-label', T.settings);
$('gear').onclick = () => visit({ settings: true });
$('back').append(icon('back'));
$('back').setAttribute('aria-label', T.back);
$('back').onclick = () => history.back();
$('together').onclick = () => choose({ together: !state.together, who: null, ...(state.by === 'agent' && { open: null, row: null }) }, 240);
$('mates').onclick = ({ target }) => { const key = target.closest('button')?.dataset.key; if (key) choose({ who: key === state.who ? null : key }, 0); };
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
  const row = event.target.closest('#heads button')?.dataset.row ?? hoverAt(event)?.row, label = scene.labels.find(({ key }) => key === row);
  if (event.target.closest('.now')) choose({ end: null, head: null });
  else if (event.target.closest('#heads button')) { if (scene.opened) choose({ row, whole: false }, 0); else visit({ open: label.group.key, row: label.group.rows.find((one) => one.key === row || one.tasks.some((task) => task.id === event.target.dataset.task))?.key ?? null }); }
  else if (event.target.closest('#lines') && state.span !== YEAR) {
    point(timeAt(clamp(placeOf(event), 0, widthOf())));
    if (scene.opened && label) choose({ row, whole: false }, 0);
  }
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
