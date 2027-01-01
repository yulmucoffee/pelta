const AGENTS = {
  claude: ['Claude Code', '#d97757'],
  codex: ['Codex', 'light-dark(#3941ff,#6681ff)'],
  grok: ['Grok', 'light-dark(#3f3f46,#d4d4d8)'],
  opencode: ['OpenCode', 'light-dark(#6b6660,#b7b1ac)'],
  antigravity: ['Antigravity', 'light-dark(#179f94,#2fa896)'],
};
const nameOf = (agent, model) => model || (agent ? own(AGENTS, agent)?.[0] || agent : T.me);
const mates = () => [...new Set(D.projects.flatMap((project) => project.told.mates.map((mate) => mate.name)))].sort();
const isTogether = () => state.together && mates().length > 0;
const PICTURES = new Map();
/** Where the picture of someone is, once it is here. */
function pictureOf(person) {
  const from = person ? D.projects.flatMap((project) => project.told.mates).find((mate) => mate.name === person && mate.face)?.face : D.face;
  if (!from) return null;
  if (!PICTURES.has(from)) {
    const picture = new Image();
    PICTURES.set(from, null);
    picture.onload = () => { PICTURES.set(from, { src: picture.src, hue: clearest(picture) }); render(); };
    picture.src = `faces/${from}`;
  }
  return PICTURES.get(from);
}
/** The strongest hue of a picture. The average of one is mostly a grey brown, and much like that of the next. */
function clearest(picture) {
  const size = 24, canvas = Object.assign(document.createElement('canvas'), { width: size, height: size }), pen = canvas.getContext('2d');
  pen.drawImage(picture, 0, 0, size, size);
  const { data } = pen.getImageData(0, 0, size, size), hues = Array.from({ length: 12 }, () => ({ weight: 0, x: 0, y: 0 }));
  for (let i = 0; i < data.length; i += 4) {
    const [r, g, b] = [data[i] / 255, data[i + 1] / 255, data[i + 2] / 255], high = Math.max(r, g, b), wide = high - Math.min(r, g, b);
    if (wide < 0.15 || !data[i + 3]) continue;
    const hue = 60 * (high === r ? (g - b) / wide + 6 : high === g ? (b - r) / wide + 2 : (r - g) / wide + 4) % 360, one = hues[Math.floor(hue / 30)];
    one.weight += wide * wide;
    one.x += wide * wide * Math.cos(hue * Math.PI / 180);
    one.y += wide * wide * Math.sin(hue * Math.PI / 180);
  }
  const most = hues.reduce((a, b) => (b.weight > a.weight ? b : a));
  if (most.weight < size * size * 0.01) return null;
  return Math.round(Math.atan2(most.y, most.x) * 180 / Math.PI + 360) % 360;
}
/** Hues and how light they are, that are told apart, and from the agents, the marks and each other. */
const PEOPLE = [[268, 0.55], [195, 0.6], [322, 0.55], [50, 0.5], [212, 0.42], [345, 0.42], [80, 0.62], [285, 0.38], [185, 0.4], [300, 0.7], [205, 0.72], [35, 0.4]];
const TAKEN = [0, 20, 135, 236], ALIKE = 24;
/** A colour for each teammate: that of their picture, unless it is much like one that is taken. */
function coloursOf(people) {
  const taken = [...TAKEN], colours = new Map(), isFree = (hue) => taken.every((other) => Math.abs((hue - other + 540) % 360 - 180) >= ALIKE);
  for (const person of people) {
    const hue = pictureOf(person)?.hue ?? null;
    if (hue === null || !isFree(hue)) continue;
    taken.push(hue);
    colours.set(person, [hue, 0.55]);
  }
  const own = taken.slice(TAKEN.length), left = PEOPLE.filter(([hue]) => own.every((other) => Math.abs((hue - other + 540) % 360 - 180) >= ALIKE));
  people.filter((person) => !colours.has(person)).forEach((person, i) => colours.set(person, left[i % left.length]));
  return colours;
}
const colorOf = (tone) => {
  if (!tone?.startsWith('person ')) return own(AGENTS, tone || '')?.[1] || 'light-dark(#8a8a8a,#8f8f8f)';
  if (tone === 'person ') return 'var(--ink)';
  const [hue, light] = scene.colours.get(tone.slice(7));
  return `light-dark(oklch(from hsl(${hue} 80% 50%) ${light} .15 h),oklch(from hsl(${hue} 80% 50%) ${light + 0.19} .13 h))`;
};
const TONES = { edit: 'var(--rest)', pass: 'var(--green)', over: 'var(--green)', fail: 'var(--red)', ask: 'var(--amber)', drop: 'var(--dim)', ship: 'var(--dim)' };
const ICONS = {
  ask: 'M12 4L21.2 19.6H2.8ZM12 10.2v4M12 16.8v.01',
  fail: 'M21 12a9 9 0 1 1-18 0a9 9 0 1 1 18 0M12 7.6v5.2M12 16.2v.01',
  done: 'M21 12a9 9 0 1 1-18 0a9 9 0 1 1 18 0M8.4 12.2l2.5 2.5 4.9-5',
  drop: 'M21 12a9 9 0 1 1-18 0a9 9 0 1 1 18 0M9 9l6 6M15 9l-6 6',
  commit: 'M3 12h5.5M15.5 12H21M15.5 12a3.5 3.5 0 1 1-7 0a3.5 3.5 0 1 1 7 0',
  ship: 'M8.6 14.8C9.2 9 13 4.3 20.4 3.6C19.7 11 15 14.8 9.2 15.4ZM8.8 11.3L5 11.8L7.6 8.3L11 7.8M12.7 15.2L12.2 19L15.7 16.4L16.2 13M7 16.5C5.2 17 4.4 18.5 4 20C5.5 19.6 7 18.8 7.5 17M15 9v.01',
  before: 'M14 6l-6 6 6 6',
  after: 'M10 6l6 6-6 6',
  back: 'M19 12H5M11 6l-6 6 6 6',
  shut: 'M6 6l12 12M18 6L6 18',
  gear: 'M10.2 5.3L10.4 2.9L13.6 2.9L13.8 5.3L15.4 6L17.3 4.5L19.5 6.7L18 8.6L18.7 10.2L21.1 10.4L21.1 13.6L18.7 13.8L18 15.4L19.5 17.3L17.3 19.5L15.4 18L13.8 18.7L13.6 21.1L10.4 21.1L10.2 18.7L8.6 18L6.7 19.5L4.5 17.3L6 15.4L5.3 13.8L2.9 13.6L2.9 10.4L5.3 10.2L6 8.6L4.5 6.7L6.7 4.5L8.6 6ZM15 12a3 3 0 1 1-6 0a3 3 0 1 1 6 0',
};
const SVG = 'http://www.w3.org/2000/svg';
/** Where now stands, and how far after it stands what comes next. */
const NOW_AT = 0.76, NEXT = 72, NEXT_ROOM = 218;
const SHORTEST = 3, BESIDE = 13;
const BEND = [24, 42], FAR = 200, FAR_BY_TOPIC = 100;
const YEARS = 12, ENTRIES = 8, CHIPS = 3;
const TITLE = 20, GAP = 32, APART = 64;
const STILL = 160;
const EDGE = 16;
/** `open` is the folder of a project. */
const HOME = { open: null, row: null, settings: false };

const $ = (id) => document.getElementById(id);
/** `row` is the task that was pressed. `end` is the time that stands where now does while the timeline has not been moved. `head` is the time the upright line was put on. `near` is the span before the year, which has no other time to show. */
const state = { ...HOME, span: FIRST, near: FIRST, end: null, head: null, together: true, who: null, unfolded: new Set(), hover: null };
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
  const el = s('svg', { viewBox: '0 0 24 24', 'aria-hidden': 'true', class: name, ...(color && { style: `color:${color}` }) });
  el.append(s('path', { d: ICONS[name] }));
  return el;
}
const nameOfPerson = (person) => person || T.me;
function face(person) {
  const picture = pictureOf(person);
  return h('span', { class: 'face', style: `--own:${colorOf(`person ${person}`)}`, 'aria-hidden': 'true' }, picture ? h('img', { src: picture.src, alt: '' }) : [...(person || T.me)][0]);
}
const FACES = 2, MOST_SHOWN = 8;
const others = (people) => people.filter(Boolean);
const faces = (people) => h('span', { class: 'faces' }, ...people.slice(0, FACES).map(face), people.length > FACES && h('small', {}, people.length - FACES > 99 ? '99+' : `+${people.length - FACES}`));
const pill = (person, agents) => h('span', { class: `pill${person ? '' : ' mine'}`, title: nameOfPerson(person) }, face(person), agents.length > 0 && h('span', { class: 'logos' }, ...agents.map((agent) => h('span', {}, logo(agent)))));
/** What is drawn once and kept is drawn again when a picture came. */
const signOf = (...parts) => JSON.stringify([...parts, [...PICTURES.values()].filter(Boolean).length, isTogether()]);
const logo = (agent) => h('i', { class: `logo ${own(AGENTS, agent || '') ? agent : agent ? 'other' : ''}`, 'aria-hidden': 'true' }, !agent && icon('commit'));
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
function moment(t) {
  const ago = Math.round((dayOf(scene.now) - dayOf(t)) / DAY);
  return ago > 1 ? `${monthDay(t)} ${clock(t)}` : ago ? `${T.yesterday} ${clock(t)}` : clock(t);
}
const isToday = (t) => dayOf(t) === dayOf(scene.now);
const when = (t) => (isToday(t) ? clock(t) : `${monthDay(t)} ${clock(t)}`);
const range = (a, b) => (b - a < MINUTE ? when(a) : dayOf(a) === dayOf(b) ? `${when(a)}–${clock(b)}` : `${when(a)}–${isToday(b) ? `${T.today} ` : ''}${when(b)}`);
async function post(action, body) {
  await fetch(action, { method: 'POST', body });
}

const isBlocked = (job) => Boolean(job?.blocked) && (job.state === 'working' || job.state === 'yours');
const troubleOf = ({ job, pull }) => [isBlocked(job) && job.blocked, pull?.failed.length > 0 && T.checks(pull.failed.join(', ')), pull?.conflicts && T.conflict].filter(Boolean).join('\n');
const failedAt = (task) => Math.max(...(task.works || [task]).map(({ pull }) => pull?.failedAt || 0));
const troublesOf = (works) => [...new Set(works.map(troubleOf).filter(Boolean))].join('\n');
/** Whether anything moved since the trouble there is. */
const isMoving = (task) => task.working || task.pull?.checked || (!isBlocked(task.job) && task.live && task.last > (task.pull?.failedAt || 0));
function statusOf(task) {
  const works = task.works || [task], has = (of) => works.some(of);
  if (has(isMoving)) return 'working';
  if (task.state !== 'open') return null;
  return has(troubleOf) ? 'issue' : has(({ pull }) => pull?.changes) ? 'changes' : has(({ pull }) => pull?.review) ? 'review' : has(({ pull }) => pull && !pull.draft) ? 'merge' : 'idle';
}
const isOnMe = (task, status) => (task.works || [task]).some((work) => (status === 'review' ? work.pull?.toMe : !work.person && (status === 'issue' ? troubleOf(work) : status === 'changes' ? work.pull?.changes : status === 'merge')));
const ASKED = ['issue', 'changes', 'review', 'merge'];
const needsMe = (task) => task.state === 'open' && ASKED.includes(statusOf(task)) && isOnMe(task, statusOf(task));
const isForeign = (title) => /[가-힣]/.test(title) !== KO;
const isSentence = (title) => !/[가-힣]$/.test(title) || /[다요죠까]$/.test(title);
/** What there is to decide: the gravest first, and of those alike the one that waits the longest. */
const asked = () => scene.tasks.filter(({ place }) => place === 'asks').sort((a, b) => ASKED.indexOf(statusOf(a)) - ASKED.indexOf(statusOf(b)) || a.last - b.last);
function headline(asks) {
  if (!asks.length) return { title: T.clear };
  const [task] = asks, status = statusOf(task), { job, pull } = (task.works || [task]).find((work) => !work.person && troubleOf(work)) || task;
  const isUnnamed = pull && isForeign(task.title);
  const what = status !== 'issue' ? status : isBlocked(job) ? 'blocked' : pull.failed.length ? 'failed' : 'conflict';
  return { of: task.project.name, title: isUnnamed ? `#${pull.number}` : task.title, ask: T.asks[what](asks.filter((other) => statusOf(other) === status).length > 1, !isUnnamed && isSentence(task.title)) };
}

const endNow = (now) => (state.span === YEAR ? now : state.end ?? now);

/** On the page of one project, or with one person picked out, only that is looked at. */
const isChosen = (task) => (!state.open || task.project.folder === state.open) && (!state.who || !isTogether() || state.span === YEAR || task.people.includes(state.who));
/** What the data says, whatever part of it is looked at. */
function gather() {
  const now = Date.now() / 1000, tasks = allTasks(D.projects, now), gaps = [...new Set(SPANS.map((_, span) => idleIn(span)))].map((idle) => gapsOf(tasks.filter(isChosen), now, idle)), ofSpan = SPANS.map((_, span) => gaps[Math.min(span, HOURS)]), year = yearsOf(D.projects, now), first = monthOf(Math.min(now, ...year.filter(isChosen).slice(0, state.unfolded.has('years') ? year.length : YEARS).map(({ start }) => start)));
  return { now, tasks, year, first, colours: coloursOf(mates()), gaps: ofSpan, scales: scalesOf(now, ofSpan, first) };
}
/** Near enough to see each thing that was done. */
const isClose = (span) => span < FIRST - 0.5;
const marksIn = (one) => (isClose(seen.span) && one.steps ? [...one.marks, ...one.steps] : one.marks);
const isByTopic = (span) => span >= WEEKS - 0.5;
/** Puts what is in view on lines. `span` is between two spans while it is being changed by hand. */
function arrange(span = state.span) {
  const { now, tasks, year } = scene, isYear = state.span === YEAR, opened = D.projects.find(({ folder }) => folder === state.open);
  if (!opened) state.open = null;
  const end = endNow(now), along = scaled(end, span), left = along - nowX() / reach(), right = along + (widthOf() - nowX()) / reach();
  const at = new Map(), rows = [], items = [];
  let y = 0;
  const put = (row, gap) => { y += gap; rows.push(row); at.set(row.key, { y, o: 1 }); for (const one of row.items || []) { items.push(one); at.set(one.id, { y, o: 1 }); } };
  if (isYear) {
    const own = year.filter(isChosen), over = own.length - YEARS, isFolded = over > 1 && !state.unfolded.has('years');
    for (const task of isFolded ? own.slice(0, YEARS) : own) put({ key: `row ${task.id}`, items: [task], year: task }, GAP);
    if (over > 1) put({ key: 'more years', unfolds: 'years', title: isFolded ? T.fold(over) : T.less }, GAP);
  } else {
    const isHere = ([from, to]) => scaled(to, span) > left && scaled(from, span) < right, isWorked = ({ parts }) => parts.some(isHere), day = todayFrom(end);
    const byProject = [...Map.groupBy(tasks.filter(isChosen), (task) => task.project)].sort(([a], [b]) => b.work.last - a.work.last);
    let lines = byProject.flatMap(([project, all]) => (isByTopic(span) ? topicLines(project, all, isWorked) : taskLines(project, all).filter(({ items }) => items.some(isWorked))));
    if (span > HOURS + 0.5 && !isByTopic(span)) lines = foldedOf(lines, (key) => state.unfolded.has(key));
    const linesIn = Map.groupBy(lines, ({ of }) => of.project);
    let before = null;
    for (const [project, all] of byProject) {
      const own = linesIn.get(project) || [];
      // One that was worked in on the same day keeps its name, so that less moves while the timeline does.
      if (!own.length && (span > TODAY || !all.some(({ parts }) => parts.some(([from, to]) => to > day && from < end)))) continue;
      if (!opened) put({ key: `head ${project.folder}`, head: project, isQuiet: !own.length }, !before ? TITLE : before.length || own.length ? APART : GAP);
      own.forEach((line, n) => put(line, !n && opened ? TITLE : GAP));
      before = own;
    }
  }
  at.set('end', { y: y + GAP, o: 1 });
  const stopped = isYear ? [] : tasks.filter((task) => task.place === 'stopped' && task.state === 'open' && isChosen(task)).sort((a, b) => b.last - a.last);
  const begun = begunFrom(items);
  Object.assign(scene, { opened, at, rows, items, stopped, begun, taken: joinsOf(items, begun), empty: !rows.length });
}
/** Lines that changed their place or what is on them. */
const layout = () => JSON.stringify([...scene.at].map(([key, { y }]) => [key, y]));

const seen = { at: new Map(), joins: new Map(), ends: new Map(), span: FIRST, end: null, covered: 0 };
let course = null, frame = 0;
/** The part of a move in which the lines that stay take their places. Those that came show in the rest of it. */
const MADE_WAY = 0.4;
const eased = (done) => 1 - (1 - clamp(done, 0, 1)) ** 4;

/** No two names are ever in one place: what left is gone at once, and what came shows when what stays has made way for it. */
function move(ms) {
  const to = scene.at, isKept = scene.items.some(({ id }) => seen.at.has(id)), isFirst = !seen.at.size;
  const from = new Map([...to].map(([key, { y }]) => [key, (isKept || isFirst) && seen.at.get(key) || { y, o: isFirst || seen.at.has(key) ? 1 : 0 }]));
  const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
  course = { from, to, way: isKept ? MADE_WAY : 0, span: [seen.span, state.span], end: [seen.end ?? scene.now, endNow(scene.now)], covered: [seen.covered, $('side').hidden ? 0 : $('side').offsetWidth + 24], start: performance.now(), ms: still ? 0 : ms };
  seen.at = new Map();
  cancelAnimationFrame(frame);
  step(performance.now());
}
function step(time) {
  const done = course.ms ? clamp((time - course.start) / course.ms, 0, 1) : 1, k = eased(done), { way } = course, settled = way ? eased(done / way) : 1, shown = eased((done - way) / (1 - way));
  for (const [key, to] of course.to) {
    const from = course.from.get(key);
    seen.at.set(key, { y: mix(from.y, to.y, settled), o: mix(from.o, to.o, shown) });
  }
  seen.span = mix(...course.span, k);
  seen.end = mix(...course.end, k);
  seen.covered = mix(...course.covered, k);
  draw();
  if (done < 1) frame = requestAnimationFrame(step);
}

/** Asked for thousands of times a frame, and only another size of the window changes it. */
let measured = 0;
function measure(span) {
  $('time').classList.toggle('brief', isByTopic(span));
  measured = $('axis').clientWidth || measured;
}
/** What the panel leaves of the timeline. */
const widthOf = () => measured - seen.covered;
const reach = () => measured * NOW_AT;
/** The timeline keeps its scale beside the panel. It is moved along only as far as now, and the word after it, need to stay in sight. */
const nowX = () => reach() - Math.max(0, seen.covered - Math.max(0, measured - reach() - NEXT_ROOM));
function scaled(t, span = seen.span) {
  const i = Math.min(Math.floor(span), YEAR - 1);
  return mix(scene.scales[i](t), scene.scales[i + 1](t), span - i);
}
let origin = {};
function X(t) {
  if (origin.scene !== scene || origin.end !== seen.end || origin.span !== seen.span || origin.wide !== widthOf()) origin = { scene, end: seen.end, span: seen.span, wide: widthOf(), x: nowX(), reach: reach(), along: scaled(seen.end) };
  return origin.x + origin.reach * (scaled(t) - origin.along);
}
const timeOf = (value, span) => timeWhere((t) => scaled(t, span), value, scene.now);
const timeAt = (x) => timeOf(scaled(seen.end) + (x - nowX()) / reach());
/** The end of the page that has `t` at `x`, or nothing when that is now. */
function endFor(t, x, span = seen.span) {
  const least = scaled(farFrom(scene.now), span) + nowX() / reach(), value = scaled(t, span) + (nowX() - x) / reach();
  return value >= 1 || least >= 1 ? null : timeOf(Math.max(value, least), span);
}
const roomFor = (px) => clamp((widthOf() - X(scene.now) - px) / 24, 0, 1);

/** The time under the upright line. While the timeline is moved, the line stays where it is on the page. */
const lineAt = () => (state.span === YEAR ? scene.now : state.head ?? state.end ?? scene.now);
const isPointing = () => lineAt() < scene.now;
/** What has its line, with what leads to it but not a long rest before it, under the upright line, or so near to it that its mark is. Much of what is done takes a moment, which no line hits. */
function under(row) {
  const x = headX(), joinOf = (one) => { const join = seen.joins.get(one.id); return join?.bend || !join?.isRest ? join : null; }, far = (one) => Math.max((joinOf(one)?.from ?? X(one.start)) - x, x - X(one.end), 0);
  const nearest = row?.items?.reduce((best, one) => (best && far(best) < far(one) ? best : one), null);
  return nearest && far(nearest) <= BESIDE && (isPointing() || nearest.end === scene.now) ? nearest : null;
}
const isSeen = (x) => x >= -1 && x <= widthOf() + 1;
const canMove = () => state.span !== YEAR;

const isFrom = (one, before) => { for (let at = scene.begun.get(one)?.from; at; at = scene.begun.get(at)?.from) if (at === before) return true; return false; };
const firstMark = (one) => X(Math.min(one.end, ...one.marks.map(({ at }) => at)));
/** How a line comes from the one it was begun from: straight on, or in one bend that crosses nothing. */
function bendOf(one, others) {
  const { from, left } = scene.begun.get(one) || {}, { y } = seen.at.get(one.id), x = X(one.start), right = X(one.end), gap = one.start - left;
  if (!from || gap > (isByTopic(seen.span) ? DAY : REST) || from.topic !== one.topic) return null;
  const began = X(left), a = seen.at.get(from.id), isRest = gap > REST, onLine = (other, low, high) => other !== one && other !== from && X(other.start) < high && X(other.end) > low;
  if (!a || Math.abs(a.y - y) < 1) return null;
  const start = Math.max(began + BESIDE, x - BEND[1]), wide = Math.min(clamp(x - start, ...BEND), right - start - 2);
  if (Math.abs(a.y - y) > (isByTopic(seen.span) ? FAR_BY_TOPIC : FAR) || wide < BEND[0] || (one.tasks && start + wide > firstMark(one))) return null;
  const between = others.filter((other) => { const at = seen.at.get(other.id).y; return at > Math.min(a.y, y) + 1 && at < Math.max(a.y, y) - 1; });
  // Those that left the same line bend alike, so that one that goes farther is never on the others.
  if (between.some((other) => onLine(other, start, start + wide) && (scene.begun.get(other)?.from !== from || X(other.start) < x))) return null;
  const taken = others.filter((other) => Math.abs(seen.at.get(other.id).y - a.y) < 1 && onLine(other, began + 1, start));
  if (!taken.every((other) => isFrom(other, from))) return null;
  return { from: start, straight: !taken.length && from.end <= left && [began, start], bend: [start, start + wide], y: a.y, isRest };
}

/** How a line goes into the one that took in what was done on it, in one bend that crosses nothing. */
function endOf(one, others) {
  const { into, at } = scene.taken.get(one) || {};
  if (!into) return null;
  // What is taken in at once comes in at one place.
  const together = others.filter((other) => scene.taken.get(other)?.into === into && scene.taken.get(other).at === at);
  const { y } = seen.at.get(one.id), to = seen.at.get(into.id).y, over = X(one.end), end = Math.max(X(at), ...together.map((other) => X(other.end) + BESIDE + BEND[0])), start = Math.max(over + BESIDE, end - BEND[1]), far = Math.abs(to - y);
  if (far < 1 || far > (isByTopic(seen.span) ? FAR_BY_TOPIC : FAR) || end > X(into.end) - 2 || X(into.start) > start) return null;
  const isInWay = (other) => { const { y: own } = seen.at.get(other.id); return other !== one && own > Math.min(y, to) - 1 && own < Math.max(y, to) + 1 && own !== to && X(other.start) < end && X(other.end) > start; };
  return others.some(isInWay) ? null : { over, bend: [start, end], y, to };
}

/** A rest shorter than this would only make a line look torn, and work shorter than `STUB` could not be seen. */
const CRUMB = 40, STUB = 28, DOTS = 6;
/** A line goes on from where it comes from to where it ends. Where nothing was done it is dotted. */
function pathsOf(one) {
  const paths = [], wide = widthOf(), { y } = seen.at.get(one.id), join = seen.joins.get(one.id), inner = join?.bend?.[1] ?? -Infinity, end = X(one.end);
  const add = (key, d, isRest) => paths.push({ key: `${one.id} ${key}`, d, one, isRest });
  const curve = (key, [from, to], at, until) => { const middle = (from + to) / 2; if (to > -60 && from < wide + 60) add(key, `M${from} ${at}C${middle} ${at} ${middle} ${until} ${to} ${until}`, false); };
  // What is left of the page is not drawn, and yet the dots of a rest move along with it.
  const across = (key, from, to, at, isRest) => {
    const left = Math.max(from, isRest ? from % DOTS - DOTS * 10 : -60), right = Math.min(to, wide + 60);
    if (right >= left) add(key, `M${left} ${at}H${Math.max(right, left + 0.1)}`, isRest);
  };
  const solid = (parts) => {
    const made = [];
    for (const part of parts) {
      const from = Math.max(X(part[0]), inner), to = Math.max(X(part[1]), from + SHORTEST);
      if (made.length && from - made.at(-1)[1] < CRUMB) made.at(-1)[1] = Math.max(made.at(-1)[1], to); else made.push([from, to]);
    }
    return made;
  };
  const parts = solid(one.parts), start = Math.max(X(one.start), inner), last = parts.at(-1);
  if (last && end - last[1] < CRUMB) last[1] = Math.max(last[1], end);
  if (parts.length && !join && !one.year) parts[0][0] = Math.min(parts[0][0], firstMark(one) - STUB);
  if (join?.straight) across('before', ...join.straight, join.y, join.straight[1] - join.straight[0] >= CRUMB);
  if (start < end) across('rest', start, end, y, true);
  if (join?.bend) curve('bend', join.bend, join.y, y);
  const went = seen.ends.get(one.id);
  if (went) { across('over', went.over, went.bend[0], y, went.bend[0] - went.over >= CRUMB); curve('into', went.bend, y, went.to); }
  parts.forEach(([from, to], i) => across(i, from, to, y));
  return paths;
}

const RANK = { ship: 6, done: 5, drop: 4, fail: 3, pass: 2, commit: 1, edit: 0 };
/** A topic goes on for days, and between marks side by side its line would not be seen. */
const CLEAR = 22, CLEAR_BY_TOPIC = 64;
/** Where a line reaches now, how it stands says more than any mark. Of marks in one place, one stands for them: that of what is named, or else the one that says the most. */
function marksOf(items, named, heads) {
  const kept = [];
  const all = items.flatMap((one) => marksIn(one).map((mark) => ({ ...mark, one, x: X(mark.at), y: seen.at.get(one.id).y })));
  for (const mark of all.sort((a, b) => named.has(b.one) - named.has(a.one) || (b.kind === 'ship') - (a.kind === 'ship') || (b.at === b.one.end) - (a.at === a.one.end) || RANK[b.kind] - RANK[a.kind] || b.at - a.at)) {
    if (isSeen(mark.x) && ![...heads, ...kept].some((other) => Math.abs(other.x - mark.x) < (isByTopic(seen.span) && other.kind ? CLEAR_BY_TOPIC : CLEAR) && Math.abs(other.y - mark.y) < 12)) kept.push(mark);
  }
  return kept;
}

/** What is to be done next with a task, for the column after now. */
function nextOf(one) {
  const some = one.tasks || [one], asks = some.filter(({ place }) => place === 'asks');
  if (asks.length) return T.next[statusOf(asks[0])] + (asks.length > 1 ? ` ${asks.length}` : '');
  const later = one.project.told.work.find((job) => job.after && ['later', 'waiting'].includes(job.state) && some.some((task) => (task.works || [task]).some(({ of }) => of === job.after)));
  return later?.goal || '';
}

function draw() {
  const nowLine = Math.min(X(scene.now), widthOf()), { at } = seen, { items } = scene;
  const lit = !isPointing() && items.some(({ id }) => id === state.hover?.id) && state.hover.id, dim = (one) => (lit && one.id !== lit ? 0.5 : 1);
  const ofProject = Map.groupBy(items, ({ project }) => project);
  seen.joins = new Map(items.map((one) => [one.id, bendOf(one, ofProject.get(one.project))]));
  seen.ends = new Map(items.map((one) => [one.id, endOf(one, ofProject.get(one.project))]));
  const named = new Set(isPointing() ? scene.rows.map(under) : []);

  keep($('svg'), items.flatMap(pathsOf).sort((a, b) => Boolean(b.isRest) - Boolean(a.isRest)), () => s('path', {}), (el, { d, one, isRest }) => {
    el.setAttribute('d', d);
    el.setAttribute('class', isRest ? 'rest' : '');
    el.style.stroke = isRest ? pale(colorOf(one.tone)) : colorOf(one.tone);
    el.style.opacity = at.get(one.id).o * dim(one);
  });
  const isNow = !isPointing(), open = items.filter((one) => !one.year && one.end === scene.now), heads = roomFor(0) ? open.map(({ id }) => ({ x: nowLine, y: at.get(id).y })) : [];
  const ends = new Map();
  for (const one of items) { const { y } = at.get(one.id); ends.set(y, Math.max(ends.get(y) ?? 0, one.end)); }
  keep($('marks'), marksOf(items, named, heads).map((mark) => ({ ...mark, key: `${mark.one.id} ${mark.kind} ${mark.at}` })), (mark) => h('div', {}, mark.kind === 'ship' && icon('ship'), h('i'), icon('done')), (el, { one, at: then, kind, x, y }) => {
    const isOver = kind === 'done' && then === ends.get(y);
    el.className = `mark ${kind}${isOver ? ' over' : ''}`;
    el.style.cssText = `left:${x}px;top:${y}px;opacity:${at.get(one.id).o};color:${isOver ? TONES.over : TONES[kind] || colorOf(one.tone)}`;
    el.style.setProperty('--dim-by', dim(one));
  });
  const firsts = firstsOf(scene.rows), again = new Set(scene.rows.flatMap(({ key, items }) => (firsts.get(key).next ? [] : items)));
  keep($('heads'), open.map((one) => ({ one, key: one.id, next: isNow ? nextOf(one) : '' })), () => h('div', {}, h('i'), h('span', { class: 'cut' })), (el, { one, next }) => {
    const { y, o } = at.get(one.id), kind = one.live ? 'live' : !one.asks ? 'idle' : again.has(one) ? 'again' : 'asks';
    if (el.kind !== kind) { el.className = el.kind = kind; el.firstChild.replaceChildren(...(kind === 'asks' ? [icon('ask')] : [])); }
    el.style.cssText = `left:${nowLine}px;top:${y}px;opacity:${o * dim(one) * roomFor(0)};--own:${one.asks && !one.live ? TONES.ask : colorOf(one.tone)}`;
    el.lastChild.hidden = !next || !roomFor(NEXT + 40);
    el.lastChild.style.cssText = `opacity:${roomFor(NEXT + 40)};max-width:${widthOf() - nowLine - NEXT - 8}px`;
    el.lastChild.textContent = next;
  });
  const most = isTogether() ? Math.max(...scene.items.map(({ people }) => others(people).length), 0) : 0;
  $('names').style.setProperty('--faces', `${[0, 26, 38][most] ?? 66}px`);
  $('names').classList.toggle('alone', !most);
  keep($('names'), scene.rows, ({ key }) => h('div', { class: 'row', 'data-key': key }), (el, row) => {
    const { y, o } = at.get(row.key), one = row.year || (row.title ? null : row.of);
    const isOn = Boolean(one) && state.row === one.id, isLit = Boolean(one && !one.year && (isPointing() ? under(row) : one.live || one.asks));
    el.style.cssText = `top:${y}px;opacity:${o * (lit && one && !row.items.some(({ id }) => id === lit) ? 0.5 : 1)}`;
    const sign = signOf(row.head?.name, row.isQuiet, row.title, row.unfolds, one?.id, one?.title, one?.topic, one?.people, one?.agent, one?.since, isLit, isOn, firsts.get(row.key), Boolean(scene.opened));
    if (el.sign === sign) return;
    el.sign = sign;
    el.className = `row${one ? ' task' : ''}${isOn ? ' on' : ''}${isLit ? ' lit' : ''}`;
    el.title = one && !row.year ? [one.original ?? one.title, isTogether() && namesOf(one.people)].filter(Boolean).join('\n') : '';
    if (row.head) return el.replaceChildren(h('button', { class: `project cut${row.isQuiet ? ' quiet' : ''}`, 'data-open': row.head.folder }, row.head.name));
    if (row.title) return el.replaceChildren(h('button', { class: 'what', 'data-unfold': row.unfolds, ...(row.isWithin && { 'aria-expanded': 'true' }) }, ...(row.isWithin ? [h('i', { class: 'logo' }), h('span', { class: 'cut' }), faces([])] : []), h('span', { class: 'cut' }, row.title)));
    if (!one) return el.replaceChildren();
    const words = row.year ? [one.project.name, one.since ? T.since(monthDay(one.since)) : T.until(monthDay(one.last))] : one.topic === undefined ? [one.title] : [one.topic, one.title];
    const { agent, topic } = firsts.get(row.key) || { agent: true, topic: true };
    el.replaceChildren(h('button', { class: 'what', 'data-unfold': row.unfolds, ...(row.unfolds ? { 'aria-expanded': 'false' } : { 'aria-pressed': String(isOn) }) }, agent ? logo(one.agent) : h('i', { class: 'logo' }), ...words.slice(0, -1).map((text) => h('span', { class: 'cut' }, topic ? text : '')), faces(others(one.people)), h('span', { class: 'cut' }, words.at(-1))));
  });
  keep($('gaps'), gapsNow().map((gap) => ({ key: gap.from, x: X(gap.from), wide: X(gap.to) - X(gap.from), days: (gap.to - gap.from) / DAY })).filter(({ x, wide, days }) => x < widthOf() && x + wide > 0 && (days >= 1 || seen.span < MONTH - 0.5)), () => h('i', {}), (el, { x, wide }) => {
    el.className = wide < 8 ? 'thin' : '';
    el.style.cssText = `left:${x}px;width:${Math.min(wide, widthOf() - x)}px;opacity:${clamp((YEAR - seen.span) * 2 - 1, 0, 1)}`;
  });
  $('now').style.cssText = `left:${nowLine}px;opacity:${roomFor(0)}`;
  $('head').hidden = isNow;
  if (!isNow) $('head').style.cssText = `left:${headX()}px;opacity:${isSeen(headX()) ? 1 : 0}`;
  $('svg').style.clipPath = `inset(-400px ${seen.covered}px -400px 0)`;
  $('time').classList.toggle('year', state.span === YEAR);
  $('time').classList.toggle('close', isClose(seen.span));
  $('area').style.height = `${at.get('end').y}px`;
  axis(open.some((one) => isNow && nextOf(one)));
}
const gapsNow = () => scene.gaps[Math.min(Math.round(seen.span), MONTH)];
/** What is written of a line alike to the one above it is written once. */
function firstsOf(rows) {
  const firsts = new Map();
  let before = null;
  for (const { key, of } of rows) {
    const isLike = of?.topic !== undefined && of.topic === before?.topic, next = of?.asks && !of.live ? nextOf(of) : '';
    firsts.set(key, { topic: !isLike, agent: !isLike || of.agent !== before.agent, next: !next || next !== before?.next });
    before = of && { topic: of.topic, agent: of.agent, next };
  }
  return firsts;
}
const pale = (colour) => `color-mix(in oklab, ${colour} 75%, var(--paper))`;
const headX = () => (state.head ? X(state.head) : nowX());

const isCurrent = (task) => task.live || task.state === 'open';
const NAMES = 5;
const namesOf = (all, people = others(all)) => people.length > 0 && T.people(people.slice(0, NAMES).join(', '), Math.max(0, people.length - NAMES));

function axis(hasNext) {
  const labels = [], wide = widthOf(), end = Math.min(X(scene.now), Math.max(nowX(), wide - 48));
  const add = (span, t, text, more) => {
    const o = clamp(1 - Math.abs(seen.span - span) * 2, 0, 1) * (more?.o ?? 1);
    if (o > 0) labels.push({ key: `${span} ${text} ${Math.round(t)}`, x: X(t), text, span, ...more, o });
  };
  const midnight = dayOf(scene.now), from = timeAt(0), step = seen.span < 0.5 ? MINUTE : 10 * MINUTE, edge = Math.round(from / step) * step, days = [];
  for (let day = dayOf(from); day < timeAt(wide); day = dayOf(day, 1)) days.push(day);
  const gaps = gapsNow().filter(({ from, to }) => X(from) < end && X(to) > 0).map(({ from, to }) => ({ text: T.gap(to - from), at: Math.min((X(from) + X(to)) / 2, end - 52 - T.gap(to - from).length * 4), from, to })), isOut = (t) => gaps.some((gap) => t > gap.from && t < gap.to);
  for (const span of [CLOSE, FIRST, HOURS, TODAY]) {
    add(span, from, moment(edge), { key: `edge ${span}`, x: 0, start: true });
    for (const gap of gaps) add(span, gap.from, gap.text, { x: gap.at });
    for (const day of days) if (day < midnight && !isOut(day)) add(span, day, weekday(day));
  }
  for (const day of days) {
    for (let hour = 1; hour < 24; hour++) {
      const t = dayOf(day, 0, hour);
      if (t > scene.now || isOut(t)) continue;
      add(HOURS, t, clock(t));
      if (hour % 3 === 0) add(TODAY, t, clock(t));
    }
  }
  if (seen.span < FIRST + 0.5) {
    for (let t = Math.ceil(from / (10 * MINUTE)) * 10 * MINUTE; t < scene.now; t += 10 * MINUTE) {
      if (isOut(t)) continue;
      add(CLOSE, t, clock(t));
      if (t % (30 * MINUTE) === 0) add(FIRST, t, clock(t));
    }
  }
  // Nights are left out one like the other. That a whole day is gone has to be told.
  const isADay = (gap) => dayOf(gap.from, 2) <= gap.to;
  for (const span of [DAYS, WEEKS]) for (const gap of gaps.filter(isADay)) add(span, gap.from, gap.text, { x: gap.at });
  for (const day of days) {
    // It stands in the middle of what is left of the day.
    const next = dayOf(day, 1), out = gaps.find(({ from, to }) => from < next && to >= next), start = X(gaps.find(({ from, to }) => from <= day && to > day)?.to ?? day), until = X(out?.from ?? Math.min(next, scene.now)), most = out && isADay(out) ? out.at - 60 : end - 53 - weekday(day).length * 4;
    for (const span of [DAYS, WEEKS]) if (until - start > GAP) add(span, day, weekday(day), { x: Math.min((start + until) / 2, most) });
    if (new Date(day * 1000).getDay() === 1) add(MONTH, day, monthDay(day));
  }
  const first = new Date(scene.first * 1000);
  for (let i = 0; i < 12; i++) {
    const start = new Date(first.getFullYear(), first.getMonth() + i, 1) / 1000, until = new Date(first.getFullYear(), first.getMonth() + i + 1, 1) / 1000;
    if (start < scene.now) add(YEAR, (start + Math.min(until, scene.now)) / 2, month(start));
  }
  const kept = [], then = moment(lineAt()), half = 8 + then.length * 4, head = isPointing() && isSeen(headX()) ? clamp(headX(), half, wide - half) : null;
  for (const label of labels) {
    if (head !== null && Math.abs(label.x + (label.start ? label.text.length * 4 : 0) - head) < half + 12 + label.text.length * 4) continue;
    const room = 4 + label.text.length * 4, left = label.start ? label.x : label.x - room, right = label.start ? label.x + room * 2 : label.x + room;
    if (left < -1 || right > end - 48 || kept.some((other) => other.span === label.span && other.right > left - 8 && other.left < right + 8)) continue;
    kept.push({ ...label, left, right });
  }
  if (head !== null) kept.push({ key: 'head', x: head, text: then, o: 1, class: 'at' });
  if (head === null || end - head > half + 60) kept.push({ key: 'now', x: end, text: X(scene.now) > wide ? T.toNow : T.now(clock(scene.now)), o: 1, class: 'now' });
  kept.push({ key: 'next', x: end + NEXT, text: T.next.name, o: hasNext ? roomFor(NEXT + 40) : 0, start: true });
  keep($('axis'), kept, () => h('span'), (el, label) => {
    el.className = label.class || '';
    el.textContent = label.text;
    el.style.cssText = `left:${label.x}px;opacity:${label.o};transform:translateX(${label.start ? 0 : -50}%)`;
  });
}

const STATES = { merged: 'done', dropped: 'drop', reverted: 'drop' };
/** What was done for a task, or in all of a project. Of a part of it, that is its tasks. */
function logOf(project, task) {
  if (task?.tasks) return [...new Map(task.tasks.map((one) => [one.n, one])).values()].map((one) => ({ key: one.id, at: one.last, agent: one.agent, model: one.model, person: one.person, icon: STATES[one.state], text: one.title })).sort((a, b) => b.at - a.at);
  if (state.span === YEAR) return (project.work?.weeks || []).map(([at, title, n]) => ({ key: `week ${at}`, at, plain: true, text: title + (n > 1 ? T.others(n - 1) : '') }));
  const of = task && new Set((task.works || [task]).map(({ n }) => n)), entries = [], said = new Set(), { tasks, log, releases } = project.work || { tasks: [], log: [], releases: [] };
  const isIts = (n, person) => (isTogether() || !person) && (!of || of.has(n));
  log.forEach((entry, i) => {
    const one = tasks[entry.task], words = `${one.id} ${entry.title}`;
    // One piece of work is often committed under the same words again and again.
    if (!isIts(entry.task, entry.person) || said.has(words)) return;
    said.add(words);
    entries.push({ key: `${i} ${entry.at}`, at: entry.at, agent: entry.agent, model: entry.agent && one.model, person: entry.person, icon: STATES[entry.state], text: entry.title });
  });
  for (const { task: at, name, at: when } of releases) {
    const one = tasks[at];
    if (one && isIts(at, one.person)) entries.push({ key: `release ${name}`, at: when, agent: one.agent, model: one.model, person: one.person, icon: 'ship', text: T.release(name) });
  }
  return entries.sort((a, b) => b.at - a.at);
}

const byline = ({ agent, model, person }) => (person ? h('span', { title: person }, face(person)) : h('span', { title: nameOf(agent, model) }, logo(agent)));
const unfolded = new Set();
/** An older day is said once, where it begins. */
function list(place, rest, key, all, most, title) {
  const isWhole = state.unfolded.has(key), entries = isWhole ? all : all.slice(0, most);
  const dayAt = (i) => (isToday(entries[i].at) ? clock(entries[i].at) : monthDay(entries[i].at));
  keep(place, entries.map((entry, i) => ({ ...entry, day: i && dayAt(i) === dayAt(i - 1) ? '' : dayAt(i), isFirst: i > 0 && dayOf(entry.at) !== dayOf(entries[i - 1].at) })), (entry) => h(entry.kind ? 'div' : 'button', { class: 'entry', 'data-key': entry.key }), (el, entry) => {
    const sign = signOf(entry);
    if (el.sign === sign) return;
    el.sign = sign;
    el.classList.toggle('first', entry.isFirst);
    const mark = entry.kind ? h('span', { class: 'kind' }, own(T.kinds, entry.kind) || '') : entry.icon ? icon(entry.icon, TONES[entry.icon]) : !entry.plain && h('i', { class: 'bullet' });
    el.replaceChildren(h('span', { class: 'when', title: when(entry.at) }, entry.day), byline(entry),
      h('span', { class: 'what' }, mark, h('span', { class: `text${entry.kind || unfolded.has(entry.key) ? ' whole' : ''}` }, entry.text), entry.name && h('small', {}, entry.name)));
  });
  rest.hidden = all.length <= most;
  rest.dataset.key = key;
  rest.textContent = title || (isWhole ? T.less : T.more(all.length - most));
  if (title) rest.setAttribute('aria-expanded', isWhole);
}
function log() {
  const project = scene.opened, entries = project && !isPanel() ? logOf(project) : [];
  $('log').hidden = !entries.length;
  $('log-name').textContent = T.log;
  list($('entries'), $('rest'), `${project?.folder} log`, entries, ENTRIES);
}

const NOTES = 5;
function notes() {
  const project = scene.opened, some = project && !isPanel() && state.span !== YEAR ? [...project.told.notes, ...(isTogether() ? project.told.mates.flatMap((mate) => mate.notes.map((note) => ({ ...note, person: mate.name }))) : [])].sort((a, b) => b.at - a.at) : [];
  $('notes').hidden = !some.length;
  $('notes-name').textContent = T.learned;
  list($('lessons'), $('notes-rest'), `${project?.folder} notes`, some.map((note) => ({ ...note, key: note.id, text: note.line })), NOTES);
}

/** What stands still takes no row. It is at the end of the page, for whoever looks for it. */
function folds() {
  const some = isPanel() || isPointing() ? [] : scene.stopped, gone = isPanel() || scene.opened ? [] : D.all.filter((project) => project.hidden);
  list($('stopped'), $('stopped-more'), 'stopped', some.map((task) => { const status = statusOf(task); return { key: task.id, at: task.last, agent: task.agent, model: task.model, person: task.person, text: task.title, name: [!scene.opened && task.project.name, status !== 'idle' && T.waits[status]].filter(Boolean).join(', ') }; }), 0, T.stopped(some.length));
  $('hidden-more').hidden = !gone.length;
  $('hidden-more').textContent = T.hidden(gone.length);
  $('hidden-more').setAttribute('aria-expanded', state.unfolded.has('hidden'));
  keep($('hidden'), state.unfolded.has('hidden') ? gone : [], ({ key, name }) => h('div', { class: 'gone' }, h('span', { class: 'cut' }, name), h('button', { class: 'act', 'data-show': key }, T.show)), () => {});
}

const isTold = (job) => job?.state === 'working' || job?.state === 'yours';
const FILES = 4;
const pathOf = (file) => file.split('/').slice(-2).join('/');
const toldOf = (job, title) => [job.goal !== title && h('p', { class: 'goal' }, job.goal), job.blocked && h('p', { class: 'issue' }, job.blocked), job.said && h('p', {}, job.said),
  job.files.length > 0 && h('p', { class: 'fine', title: job.files.join('\n') }, job.files.slice(0, FILES).map(pathOf).join(', ') + (job.files.length > FILES ? T.others(job.files.length - FILES) : '')), job.check && h('p', { class: 'fine' }, h('code', {}, job.check.command), ` ${job.check.passed ? T.passed : T.failed}`)].filter(Boolean);
/** What is known of the task that was pressed, beside the timeline. It stays while the timeline is moved. */
function side() {
  const task = !isPanel() && state.span !== YEAR && state.row && (scene.tasks.find(({ id }) => id === state.row) || scene.rows.find(({ of }) => of?.id === state.row)?.of);
  $('side').hidden = !task;
  $('page').classList.toggle('split', Boolean(task));
  if (!task) return;
  const { id: key, works, people, title } = task, status = !task.tasks && isCurrent(task) && statusOf(task), parts = [];
  $('title').textContent = title;
  $('title').title = task.original ?? title;
  $('status').textContent = own(T.waits, status) || own(T.work, task.state) || '';
  $('status').className = status === 'issue' ? 'issue' : '';
  $('trouble').textContent = works ? troublesOf(works.map(({ pull }) => ({ pull }))) : '';
  if (works) {
    const isAll = people.length <= MOST_SHOWN + 1 || state.unfolded.has(`${key} people`);
    for (const person of isAll ? people : people.slice(0, MOST_SHOWN)) {
      const some = works.filter((work) => (work.person || '') === person);
      parts.push({ key: `${key} ${person}`, title, person, agents: [...new Set(some.flatMap((work) => work.agents))], status: people.length > 1 && statusOf({ state: 'open', works: some }), jobs: some.map((work) => work.job).filter(isTold) });
    }
    if (people.length > MOST_SHOWN + 1) parts.push({ key: `${key} people`, more: isAll ? T.less : T.more(people.length - MOST_SHOWN) });
  } else if (isTold(task.job)) parts.push({ key, jobs: [task.job] });
  keep($('handoff'), parts, () => h('div', {}), (el, part) => {
    const sign = signOf(part);
    if (el.sign === sign) return;
    el.sign = sign;
    if (part.more) return el.replaceChildren(h('button', { class: 'more', 'data-key': part.key }, part.more));
    el.replaceChildren(...[part.agents && h('p', { class: 'by' }, pill(part.person, part.agents), part.status && h('span', {}, T.waits[part.status])), ...part.jobs.flatMap((job) => toldOf(job, title))].filter(Boolean));
  });
  list($('its-log'), $('its-rest'), `${key} log`, logOf(task.project, task), ENTRIES);
}

/** Of many, those who moved last. */
function shownOf(names) {
  const most = MOST_SHOWN;
  if (names.length <= most) return names;
  const last = new Map();
  for (const mate of D.projects.flatMap((project) => project.told.mates)) last.set(mate.name, Math.max(last.get(mate.name) || 0, ...mate.work.map((job) => job.at)));
  const latest = new Set([...names].sort((a, b) => last.get(b) - last.get(a)).slice(0, most));
  return names.filter((name) => latest.has(name) || name === state.who);
}
/** Which projects to look at is asked once, before the first look. One needs no asking. */
const isAsking = () => !D.asked && D.all.length > 1;
const isPanel = () => state.settings || isAsking();
function header() {
  const asks = asked(), isHome = !isPanel() && !scene.opened && D.all.length > 0;
  const { of, title, ask } = isAsking() ? { title: T.which } : state.settings ? { title: T.settings } : scene.opened ? { title: scene.opened.name } : isHome ? headline(asks) : { title: T.connected };
  $('say').replaceChildren(...[of && h('span', {}, of), h('b', { class: 'cut', title }, title), ask && h('b', {}, ask)].filter(Boolean));
  const chips = isHome ? asks.filter(({ pull }) => pull) : [];
  const fill = (count) => {
    keep($('chips'), chips.slice(0, count).map((task) => ({ key: task.id, task })), () => h('a', { target: '_blank', rel: 'noreferrer' }, h('b'), h('span', { class: 'cut' })), (el, { task }) => {
      el.href = `https://github.com/${task.project.place}/pull/${task.pull.number}`;
      el.title = task.original;
      el.firstChild.textContent = `#${task.pull.number}`;
      el.lastChild.textContent = task.title;
    });
    $('chips').dataset.more = chips.length > count ? `+${chips.length - count}` : '';
  };
  for (let count = Math.min(CHIPS, chips.length); ; count--) {
    fill(count);
    if (count < 2 || $('chips').scrollWidth <= $('chips').clientWidth) break;
  }
  $('sub').hidden = D.all.length > 0 || isPanel();
  $('sub').textContent = T.first;
  $('back').hidden = isAsking() || (!state.settings && !scene.opened);
  $('gear').style.visibility = isPanel() ? 'hidden' : '';
  $('hide').hidden = isPanel() || !scene.opened;
  document.querySelector('.tabs').style.visibility = isPanel() ? 'hidden' : '';
  const some = scene.opened ? scene.opened.told.mates.map((mate) => mate.name) : mates(), shown = shownOf(some);
  $('team').hidden = !some.length;
  $('together').setAttribute('aria-checked', String(state.together));
  $('together').textContent = T.together;
  keep($('mates'), state.together ? shown.map((name) => ({ key: name })) : [], ({ key }) => h('button', { 'data-key': key, title: key, 'aria-label': key }), (el, { key }) => { el.replaceChildren(face(key)); el.setAttribute('aria-pressed', String(key === state.who)); });
  $('mates').dataset.more = shown.length < some.length ? `+${some.length - shown.length}` : '';
  $('mates').classList.toggle('one', Boolean(state.who));
  $('span').value = state.span;
  const still = state.span === YEAR;
  $('before').disabled = still || timeAt(0) <= farFrom(scene.now) + DAY;
  $('after').disabled = still || !state.end;
  $('today').disabled = still || !(state.end || state.head);
}

function tell(text) {
  $('gone').textContent = text;
  $('gone').hidden = !text;
}
/** A project that cannot be drawn is left out and named, so that the others still show. */
function render(ms = 0) {
  if (!D) return;
  try { return paint(ms); } catch (error) { console.error(error); }
  const were = { ...state }, all = D.projects;
  const isDrawn = (projects) => {
    Object.assign(state, were);
    D.projects = projects;
    try { paint(0); return true; } catch { return false; }
  };
  const sound = all.filter((project) => isDrawn([project]));
  isDrawn(sound);
  tell(T.undrawn(all.filter((project) => !sound.includes(project)).map((project) => project.name).join(', ')));
}
function paint(ms) {
  scene = gather();
  seen.end ??= endNow(scene.now);
  $('time').hidden = isPanel() || !D.all.length;
  measure(state.span);
  arrange();
  header();
  notes();
  aside();
  $('settings').hidden = !isPanel();
  if (isPanel()) return panel();
  $('none').textContent = T.nothing;
  log();
  side();
  move(ms);
}

const setHidden = (isHidden, keys) => post(isHidden ? 'hide' : 'show', JSON.stringify(keys));
/** What is chosen on the first page, before it is said. */
let picked = null;
function panel() {
  const items = [], isFirst = isAsking();
  if (isFirst) picked ??= new Set(D.all.filter(({ last }) => last > scene.now - LONG_REST).map(({ key }) => key));
  else if (D.all.length) items.push({ key: 'projects', head: T.projects });
  for (const { key, name, hidden } of D.all) items.push({ key: `project ${key}`, name, isOn: isFirst ? picked.has(key) : !hidden, press: isFirst ? () => { if (!picked.delete(key)) picked.add(key); render(); } : () => setHidden(!hidden, [key]) });
  if (!isFirst) {
    items.push({ key: 'agents', head: T.agents });
    for (const [agent, link] of Object.entries(D.links)) if (link !== 'not installed') items.push({ key: `agent ${agent}`, agent, name: nameOf(agent), isOn: link !== 'not connected', by: link === 'plugin' && T.plugin, press: () => post(link === 'connected' ? 'disconnect' : 'connect', agent) });
  }
  keep($('choices'), items, ({ head, agent }) => (head ? h('h2', {}, head) : h('button', { class: 'setting', role: 'switch' }, agent && logo(agent), h('span', { class: 'cut' }), h('small'), h('i'))), (el, item) => {
    if (item.head) return;
    el.querySelector('.cut').textContent = item.name;
    el.querySelector('small').textContent = item.by || '';
    el.setAttribute('aria-checked', String(item.isOn));
    el.disabled = Boolean(item.by);
    el.onclick = item.press;
  });
  $('start').hidden = !isFirst;
  $('start').disabled = !picked?.size;
  $('start').textContent = T.start;
}

function hoverAt(event) {
  const box = $('lines').getBoundingClientRect(), x = event.clientX - box.left, y = event.clientY - box.top;
  const label = event.target.closest?.('.row')?.dataset.key;
  if (label) { const one = scene.rows.find(({ key }) => key === label)?.items?.at(-1); return one && { id: one.id }; }
  const near = scene.items.filter((one) => Math.abs(scene.at.get(one.id).y - y) <= 14 && x >= X(one.start) - 8 && x <= X(one.end) + 13);
  const one = near.find((some) => x >= X(some.start) && x <= X(some.end)) || near[0];
  if (!one) return null;
  if (one.year) return { id: one.id, x, y, one, text: `${monthDay(one.start)}–${monthDay(one.last)}`, time: '' };
  const some = one.tasks ? one.tasks.filter((task) => x >= X(task.start) - 8 && x <= X(task.end) + 8) : [one], marks = marksIn(one).filter((mark) => Math.abs(X(mark.at) - x) <= 13);
  const titles = some.slice(0, MANY).map((task) => task.title), more = some.length > MANY ? T.fold(some.length - MANY) : '';
  return { id: one.id, x, y, one, text: [...titles, more, !one.tasks && troublesOf(one.works || [one]), ...(one.tasks && !isClose(seen.span) ? [] : marks.map(({ text }) => text))].filter(Boolean).join('\n'), time: some.length ? (some.some((task) => task.end === scene.now) ? T.since(when(Math.min(...some.map((task) => task.start)))) : range(Math.min(...some.map((task) => task.start)), Math.max(...some.map((task) => task.end)))) : '' };
}
const MANY = 6;
function hover(found) {
  const same = found?.id === state.hover?.id;
  state.hover = found;
  $('tip').hidden = !found?.text;
  if (found?.text) {
    const { one } = found, isByTask = isTogether() && !one.year, name = isByTask ? namesOf(one.people) : nameOf(one.agent, one.model);
    $('tip').replaceChildren(h('span', { class: 'who' }, isByTask && name ? faces(others(one.people)) : logo(one.agent), name || ''), h('span', { class: 'text' }, found.text), ...(found.time ? [h('small', {}, found.time)] : []));
    const left = $('lines').offsetLeft, wide = $('area').clientWidth - seen.covered;
    $('tip').style.left = `${clamp(left + found.x + 12, 0, wide - $('tip').offsetWidth - 8)}px`;
    $('tip').style.top = `${found.y + 18}px`;
  }
  if (!same) draw();
}

/** What stands around the rows and changes with them. */
function aside() {
  folds();
  $('none').hidden = !scene.empty;
}
let settling = 0;
/** Moves the timeline under the upright line, which stays where it was put. */
function hold(span, end) {
  const x = headX();
  if (state.hover) hover(null);
  if (isByTopic(span) !== isByTopic(seen.span)) measure(span);
  seen.span = span;
  seen.end = end ?? scene.now;
  state.end = end;
  if (state.head) state.head = pointed(timeAt(x));
  clearTimeout(settling);
  const were = layout();
  arrange(span);
  const isChanged = were !== layout();
  if (isChanged) move(240);
  course.span = [span, span];
  course.end = [seen.end, seen.end];
  if (isChanged) aside(); else draw();
}
const drag = (px) => hold(seen.span, endFor(seen.end, nowX() + px));
const settle = (change = {}) => { settling = setTimeout(() => choose(change, 320), STILL); };

/** Beside now, it is now that is meant. */
const pointed = (t) => (X(scene.now) - X(t) > 6 ? Math.max(t, farFrom(scene.now)) : state.end ? scene.now : null);
function point(t) {
  state.head = pointed(t);
  aside();
  draw();
}
const placeAt = (t, end, span) => nowX() + reach() * (scaled(t, span) - scaled(end ?? scene.now, span));
const endWith = (head, span, end) => (!head || isSeen(placeAt(head, end, span)) ? end : endFor(head, nowX() / 2, span));

function look(span) {
  if (span === YEAR) return choose({ span }, 800);
  const { head } = state, x = state.span === YEAR ? nowX() / 2 : headX();
  choose({ span, near: span, end: head || state.end ? endFor(lineAt(), x, span) : null }, 560 + 80 * Math.abs(span - state.span));
}
const lastBefore = (t) => Math.max(...scene.tasks.flatMap((task) => task.parts).map(([, to]) => to).filter((to) => to < t), farFrom(scene.now));
/** The last thing done in the days of a page is what there is to see of it, so the line is put there. */
function page(way) {
  const { span } = state;
  if (span <= HOURS) {
    const along = scaled(state.end ?? scene.now, span) + way, end = along < 0.95 ? timeOf(along, span) : null;
    return choose({ end, head: end && lastBefore(end) });
  }
  const last = state.end ? timeOf(scaled(state.end, span) + (widthOf() - nowX()) / reach(), span) - MINUTE : scene.now, day = dayOf(last, way * SPANS[span]);
  if (day >= dayOf(scene.now)) return choose({ end: null, head: null });
  const end = endFor(dayOf(day, 1), widthOf(), span), head = lastBefore(dayOf(day, 1));
  choose({ end, head: isSeen(placeAt(head, end, span)) ? head : null });
}

function zoom(by, x) {
  if (state.span === YEAR) {
    if (by < 0) choose({ span: MONTH, near: MONTH });
    return;
  }
  const t = timeAt(x), span = clamp(seen.span + by, CLOSE, YEAR - 0.6), next = span > YEAR - 0.8 ? YEAR : Math.min(Math.round(span), MONTH);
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
  history.pushState({ ...HOME, ...place, from: history.state }, '');
  arrive(place);
}
function leave() {
  const { from } = history.state || {};
  history.replaceState(from, '');
  arrive(from);
}
function arrive(place) {
  scrollTo(0, 0);
  choose({ ...HOME, ...place });
}

$('gear').append(icon('gear'));
$('gear').setAttribute('aria-label', T.settings);
$('gear').onclick = () => visit({ settings: true });
$('back').append(icon('back'));
$('back').setAttribute('aria-label', T.back);
$('back').onclick = leave;
$('together').onclick = () => choose({ together: !state.together, who: null }, 240);
$('mates').onclick = ({ target }) => { const key = target.closest('button')?.dataset.key; if (key) choose({ who: key === state.who ? null : key }, 0); };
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
$('hide').textContent = T.hide;
$('hide').onclick = () => { setHidden(true, [scene.opened.key]); leave(); };
$('hidden').onclick = ({ target }) => { if (target.dataset.show) setHidden(false, [target.dataset.show]); };
$('start').onclick = () => setHidden(true, D.all.map(({ key }) => key).filter((key) => !picked.has(key)));
$('hidden-more').onclick = () => unfold('hidden');
$('stopped').addEventListener('click', (event) => {
  const task = scene.stopped.find(({ id }) => id === event.target.closest('.entry')?.dataset.key);
  if (!task) return;
  event.stopPropagation();
  press(task.id);
});
function press(row) {
  choose({ row: state.row === row ? null : row }, 320);
}
const shut = () => press(state.row);
$('shut').append(icon('shut'));
$('shut').onclick = shut;
$('shut').setAttribute('aria-label', T.shut);
$('names').onclick = ({ target }) => {
  const row = scene.rows.find((one) => one.key === target.closest('.row')?.dataset.key), open = target.dataset.open || (row?.year && !scene.opened && row.year.project.folder);
  const one = !row?.year && row?.of, key = row?.unfolds;
  if (key) unfold(key); else if (open) visit({ open }); else if (one) press(one.id);
};
const unfold = (key) => { if (!state.unfolded.delete(key)) state.unfolded.add(key); render(320); };
$('page').addEventListener('click', ({ target }) => {
  const more = target.closest('.more')?.dataset.key, entry = target.closest('button.entry');
  if (more) unfold(more);
  if (!entry || String(getSelection())) return;
  const key = entry.dataset.key;
  if (!unfolded.delete(key)) unfolded.add(key);
  entry.querySelector('.text').classList.toggle('whole');
  render();
});
const placeOf = (event) => event.clientX - $('axis').getBoundingClientRect().left;
let held = null;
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
  if (!ruler && !event.target.closest('#lines, .row')) return;
  held = { x, y: event.clientY, points: Boolean(ruler || onNow || event.target.closest('#head')), moved: false };
  if (ruler && !onNow && x >= 0) { point(timeAt(x)); held.moved = true; follow(event); }
});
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
addEventListener('popstate', ({ state: place }) => {
  if (place && place.open === state.open && !place.settings && !state.settings) choose({ row: place.row }); else arrive(place);
});
addEventListener('keydown', ({ key, altKey, ctrlKey, metaKey, target }) => {
  if (!scene || target === $('span') || altKey || ctrlKey || metaKey) return;
  if (key === 'Escape' && !isAsking()) { if (state.head) choose({ head: null }, 0); else if (state.row) shut(); else if (state.open || state.settings) leave(); }
  const way = { ArrowLeft: -1, ArrowRight: 1 }[key];
  if (!way || isPanel() || state.span === YEAR) return;
  const t = Math.max(lineAt() + way * SPANS[state.span] * HOUR, farFrom(scene.now));
  const head = t < scene.now ? t : null;
  choose({ head, end: endWith(head ?? scene.now, state.span, state.end) }, 240);
});
addEventListener('resize', () => render());

document.documentElement.lang = locale;
Object.assign(state, history.state);
/** A task is known by its place and when it began, which stay as others come before it. */
function known(data) {
  for (const { folder, work } of data.projects) {
    const seen = new Map(), say = (words) => { const name = own(work.names, words); return name && !isForeign(name) ? name : words; };
    for (const task of work.tasks) {
      const id = `${folder}|${task.parts[0][0]}`, n = seen.get(id) || 0;
      seen.set(id, n + 1);
      task.id = n ? `${id} ${n}` : id;
      task.original = task.title;
      task.topic = say(task.topic);
      task.title = (isForeign(task.title) && task.name) || say(task.title);
      // That it was committed is all there is to tell where the words are those of the task.
      for (const step of task.steps) if (step[1] === 'commit') step[2] = step[2].map(say).filter((words) => words !== task.title);
      if (task.title !== task.original && task.pull && isForeign(task.pull.title)) task.pull.title = '';
    }
  }
  return data;
}
const events = new EventSource('events');
events.onmessage = ({ data }) => { const before = D; D = known(JSON.parse(data)); if (before && before.version !== D.version) return location.reload(); tell(''); render(before ? 320 : 0); };
events.onerror = () => setTimeout(() => { if (events.readyState !== EventSource.OPEN) tell(T.gone); }, 8000);
events.onopen = () => tell('');
setInterval(() => { if (!course || performance.now() > course.start + course.ms) render(); }, 15000);
