const MINUTE = 60, HOUR = 60 * MINUTE, DAY = 24 * HOUR, WEEK = 7 * DAY;
const LIVE = 20 * MINUTE, REST = 2 * HOUR, LONG_REST = 2 * WEEK;
const CLOSE = 0, FIRST = 1, HOURS = 2, TODAY = 3, DAYS = 4, WEEKS = 5, MONTH = 6, YEAR = 7;
const SPANS = [1 / 24, 1 / 8, 1 / 4, 1, 3, 7, 30];
/** With nothing done for as long as this, that time is left out of a span and takes a sixth of it. From a day on it is as in six hours. */
const idleIn = (span) => SPANS[Math.min(span, HOURS)] * DAY;

/** As many lines as are taken in at once. */
const ROWS = 20;

const clamp = (value, low, high) => Math.min(Math.max(value, low), high);
const mix = (a, b, k) => a + (b - a) * k;
const own = (words, key) => (Object.hasOwn(words, key) ? words[key] : undefined);

function dayOf(t, days = 0, hours = 0) {
  const at = new Date(t * 1000);
  return new Date(at.getFullYear(), at.getMonth(), at.getDate() + days, hours).getTime() / 1000;
}
/** Evening work belongs to the next day, so today begins the evening before. */
const todayFrom = (now) => dayOf(now, -1, new Date(now * 1000).getHours() < 12 ? 12 : 18);

function tasksOf(project, now) {
  const mates = new Map(project.told.mates.map((mate) => [mate.name, mate])), releases = Map.groupBy(project.work?.releases || [], ({ task }) => task);
  return (project.work?.tasks || []).flatMap((task, n) => {
    if (task.person && !isTogether()) return [];
    const last = task.parts.at(-1)[1], state = task.state === 'open' && last < weekFrom(now) ? 'left' : task.state;
    const live = (state === 'open' || state === 'direct') && (task.working || now - last <= LIVE);
    const parts = live ? [...task.parts.slice(0, -1), [task.parts.at(-1)[0], now]] : task.parts;
    const job = task.of && (task.person ? mates.get(task.person) : project.told).work.find((some) => some.id === task.of);
    const marks = [...task.failures.map(([at, names]) => ({ at, kind: 'fail', text: T.checks(names.join(', ')) })), ...(releases.get(n) || []).map(({ at, name }) => ({ at, kind: 'ship', text: T.release(name) }))];
    const steps = task.steps.map(([at, kind, what]) => ({ at, kind, text: T.step(kind, what) }));
    return [{ ...task, n, job, parts, marks, steps, tone: task.person ? `person ${task.person}` : task.agent, people: [task.person || ''], project, state, last, live, start: parts[0][0] }];
  });
}

/** Stretches of time in order, with those that touch as one. */
function united(parts, gap = 0) {
  const made = [];
  for (const [from, to] of parts.toSorted((a, b) => a[0] - b[0])) {
    if (made.length && from <= made.at(-1)[1] + gap) made.at(-1)[1] = Math.max(made.at(-1)[1], to); else made.push([from, to]);
  }
  return made;
}

/** What people do together is told by task: open work on the same one is one line, whoever is at it. */
function joined(tasks) {
  const made = [...Map.groupBy(tasks.filter((task) => task.state === 'open'), (task) => task.same).values()].map((some) => {
    const works = some.sort((a, b) => Boolean(a.person) - Boolean(b.person) || b.live - a.live || b.last - a.last), [first] = works, parts = united(works.flatMap((task) => task.parts));
    return {
      ...first, works, parts, marks: works.flatMap((task) => task.marks), steps: works.flatMap((task) => task.steps), title: (works.length > 1 && works.find((task) => task.pull?.title)?.pull.title) || first.title, people: [...new Set(works.flatMap((task) => task.people))],
      live: works.some((task) => task.live), start: parts[0][0], last: Math.max(...works.map((task) => task.last)),
    };
  });
  return [...tasks.filter((task) => task.state !== 'open'), ...made];
}

/** Whether a task still goes on, waits for someone, or is over, and with that where its line ends. */
function placed(task, now) {
  const isDropped = task.state === 'dropped' || task.state === 'reverted';
  if (isDropped || task.state === 'merged' || (task.state === 'direct' && !task.live)) {
    const mark = { at: task.last, kind: isDropped ? 'drop' : 'done', text: [T.work[task.state], task.why].filter(Boolean).join('\n') };
    return { ...task, place: 'done', end: task.last, marks: task.state === 'direct' ? task.marks : [...task.marks, mark] };
  }
  if (needsMe(task)) return { ...task, place: 'asks', asks: true, end: now };
  const isOn = task.live || statusOf(task) === 'working' || (task.state === 'open' && task.last >= todayFrom(now));
  return isOn ? { ...task, place: 'working', end: now } : { ...task, place: 'stopped', end: task.last };
}
/** What nobody touched for longer than a day was not going on meanwhile, so it is more than one stretch. */
function stretched(task) {
  const stretches = united(task.parts, DAY);
  return stretches.map(([start, end], i) => {
    const isIn = (at) => at >= start && (i === stretches.length - 1 || at <= end), own = { ...task, start, parts: task.parts.filter(([from]) => isIn(from)), marks: task.marks.filter(({ at }) => isIn(at)), steps: task.steps.filter(({ at }) => isIn(at)) };
    return i === stretches.length - 1 ? own : { ...own, id: `${task.id} ${start}`, end, last: end, live: false, asks: false, place: 'done' };
  });
}
function allTasks(projects, now) {
  return projects.flatMap((project) => {
    const all = tasksOf(project, now), tasks = (isTogether() ? joined(all) : all).flatMap((task) => stretched(placed(task, now))).filter((task) => task.end >= farFrom(now));
    const drawn = new Map(tasks.flatMap((task) => (task.works || [task]).map(({ n }) => [n, task])));
    for (const task of tasks) task.from = drawn.get(task.from);
    const landedAt = new Map(tasks.filter(({ state }) => state === 'merged').map(({ title, end }) => [title, end]));
    // One closed for another of the same name ended as that one did.
    for (const task of tasks) if (task.state === 'dropped' && landedAt.get(task.title) >= task.start) Object.assign(task, { end: Math.min(task.end, landedAt.get(task.title)), marks: task.marks.filter(({ kind }) => kind !== 'drop') });
    for (const task of tasks) Object.assign(task, { takes: (task.takes || []).map(([at, n]) => ({ at, task: drawn.get(n) })) });
    return tasks;
  });
}

const most = (names) => [...Map.groupBy(names, (name) => name)].sort((a, b) => b[1].length - a[1].length)[0][0];
const latest = (tasks) => tasks.reduce((a, b) => (b.last > a.last ? b : a));
/** One line of several tasks. What has less than three days between is one stretch of it. */
function lineOf(project, key, title, topic, all) {
  const about = (some) => ({ project, tone: most(some.map((task) => task.tone)), agent: most(some.map((task) => task.agent)), people: [...new Set(some.flatMap((task) => task.people))].sort() });
  const items = united(all.map((task) => [task.start, task.end]), 3 * DAY).map(([start, end]) => {
    const some = all.filter((task) => task.start >= start && task.start <= end);
    return { ...about(some), id: `${key} ${start}`, topic, tasks: some, start, end, parts: united(some.flatMap((task) => task.parts), REST), marks: some.flatMap((task) => task.marks), steps: some.flatMap((task) => task.steps), live: some.some((task) => task.live), asks: some.some((task) => task.asks) };
  });
  return { key, items, of: { ...about(all), id: key, title, topic, tasks: all, live: items.some((one) => one.live), asks: items.some((one) => one.asks) } };
}

/** The steps of one task are over on the way, and only the last is the end of it. */
const oneTask = (line) => ({ ...line, items: line.items.map((one) => ({ ...one, parts: united(one.parts, REST), marks: one.marks.filter(({ kind, at }) => kind !== 'done' || at === one.end) })) });
/** What goes on is first, then what waits. It goes by now alone, so that a line keeps its place wherever the timeline is. */
const turnOf = ({ live, place }) => (live ? 0 : place === 'done' ? 2 : 1);
/** The tasks of a project, by its parts. It is one task whoever went on with it, in however many pull requests, and also when one was closed for another of the same name.
 *  What began after another was over goes on in its line, and what began meanwhile has one of its own. So a part has as many lines as were worked on at once, and they are the same wherever the timeline is. */
function taskLines(project, tasks, isInView) {
  const begunAgain = new Set(tasks.filter(({ state }) => state === 'dropped').map(({ title }) => title));
  const all = [...Map.groupBy(tasks, ({ n, job, whole, title }) => job?.id ?? (whole || (begunAgain.has(title) ? title : n))).values()].flatMap((some) => {
    const last = latest(some), isOne = some.every(({ n }) => n === last.n), { items, of } = isOne ? { items: some, of: last } : oneTask(lineOf(project, `task ${last.id}`, last.whole || last.title, last.topic, some));
    for (const one of items) one.of = of;
    return items;
  });
  const least = (some, of) => Math.min(...some.map(of)), turn = ({ of }) => turnOf(latest(of.tasks || [of]));
  const inOrder = [...Map.groupBy(all, ({ of }) => of.topic)].sort(([a, some], [b, others]) => !a - !b || least(some, turn) - least(others, turn) || least(some, ({ end }) => -end) - least(others, ({ end }) => -end));
  return inOrder.flatMap(([topic, some]) => {
    const lanes = [];
    for (const one of some.sort((a, b) => a.start - b.start || b.end - a.end)) {
      const free = lanes.findIndex((lane) => lane.at(-1).end <= one.start), lane = lanes[free] || [], before = lane.at(-1);
      if (free < 0) lanes.push(lane);
      one.after = before && one.start - before.end <= REST ? before : null;
      one.beside = one.after ? [] : lanes.filter((other) => other !== lane).map((other) => other.at(-1)).filter(({ end }) => end > one.start);
      lane.push(one);
    }
    // The one that was begun last is next to the first, so that none has to cross another.
    const [first, ...others] = lanes.map((lane, n) => ({ key: `lane ${project.folder}|${topic}|${n}`, items: lane.filter(isInView) }));
    return [first, ...others.reverse()].filter(({ items }) => items.length).map((lane) => ({ ...lane, of: lane.items.at(-1).of, place: least(lane.items, turn) }));
  });
}
/** With more lines than fit in a page, what is over in one part of a project is one line of it, the largest first. */
function foldedOf(lines, isOpen) {
  let over = lines.length - ROWS;
  const keyOf = ({ of }) => `fold ${of.project.folder}|${of.topic}`, done = Map.groupBy(lines.filter(({ place }) => place === 2), keyOf);
  for (const [key, some] of [...done].sort(([, a], [, b]) => b.length - a.length)) {
    if (over <= 0 || some.length < 3) done.delete(key); else if (!isOpen(key)) over -= some.length - 1;
  }
  return lines.flatMap((line) => {
    const key = keyOf(line), some = line.place === 2 && done.get(key);
    if (!some) return [line];
    if (isOpen(key)) return some.at(-1) === line ? [line, { key, title: T.less, unfolds: key, isWithin: true, of: { project: line.of.project } }] : [line];
    return some[0] === line ? [{ ...lineOf(line.of.project, key, T.tasks(some.flatMap(({ items }) => items).length), line.of.topic, some.flatMap(({ items }) => items.flatMap((one) => one.tasks || [one]))), unfolds: key }] : [];
  });
}
/** The lines that still went on when each was begun, the longest first. */
function begunFrom(items) {
  const lineOfTask = new Map(items.flatMap((one) => (one.tasks || [one]).map((task) => [task, one])));
  return new Map(items.flatMap((one) => {
    const from = one.of ? one.beside : [lineOfTask.get((one.tasks || [one]).reduce((a, b) => (b.start < a.start ? b : a)).from)];
    const meanwhile = from.filter((other) => other && other !== one && other.start < one.start && other.end > one.start && items.includes(other));
    return meanwhile.length ? [[one, meanwhile]] : [];
  }));
}
/** What was over and then went into work that goes on, and when. Each goes into one: the first on the same part of the project that took it in. */
function joinsOf(items) {
  const lineOfTask = new Map(items.flatMap((one) => (one.tasks || [one]).map((task) => [task, one]))), joins = new Map();
  const takes = items.flatMap((into) => (into.tasks || [into]).flatMap((task) => (task.takes || []).map((took) => ({ into, at: took.at, one: lineOfTask.get(took.task) })))).sort((a, b) => a.at - b.at);
  for (const { into, at, one } of takes) if (one && one !== into && one.topic === into.topic && !joins.has(one) && one.end <= at && at - one.end <= REST) joins.set(one, { into, at });
  return joins;
}
/** A line for each part of the project with a task that is in view. They too are in one order wherever the timeline is. */
function topicLines(project, tasks, isInView) {
  const inOrder = [...Map.groupBy(tasks, (task) => task.topic)].sort(([a, some], [b, others]) => !a - !b || latest(others).last - latest(some).last);
  const topics = inOrder.map(([topic, all]) => [topic, all.filter(isInView)]).filter(([, all]) => all.length);
  const lines = topics.map(([topic, all]) => lineOf(project, `topic ${project.folder}|${topic}`, topic || (project.sorting ? T.sorting : topics.length > 1 ? T.untold : T.all), undefined, all));
  return lines;
}

function yearsOf(projects, now) {
  const from = yearFrom(now), found = new Map();
  for (const project of projects) {
    for (const [hour, agent, n] of project.work?.hours || []) {
      const at = hour * HOUR;
      if (at < from) continue;
      const key = project.folder, one = found.get(key) || { key, project, days: new Set(), agents: new Map(), weeks: [] };
      one.days.add(dayOf(at));
      one.agents.set(agent, (one.agents.get(agent) || 0) + n);
      found.set(key, one);
    }
  }
  const made = [...found.values()].map((one) => {
    const days = [...one.days].sort((a, b) => a - b), parts = [];
    for (const day of days) {
      const last = parts.at(-1);
      if (last && day - last[1] <= LONG_REST) last[1] = day + DAY; else parts.push([day, day + DAY]);
    }
    const last = days.at(-1), live = last >= dayOf(now, -1);
    parts.at(-1)[1] = live ? now : Math.min(last + DAY, now);
    const agent = [...one.agents].sort((a, b) => b[1] - a[1])[0][0];
    const task = { tone: agent, people: [''], id: `year ${one.key}`, project: one.project, agent, parts, start: days[0], last, end: parts.at(-1)[1], state: 'direct', marks: [] };
    return { ...task, year: true, since: live ? days[0] : null };
  });
  return made.sort((a, b) => b.last - a.last || b.start - a.start);
}

const monthOf = (t) => new Date(new Date(t * 1000).getFullYear(), new Date(t * 1000).getMonth(), 1).getTime() / 1000;
function yearFrom(now) {
  const at = new Date(now * 1000);
  return new Date(at.getFullYear(), at.getMonth() - 11, 1).getTime() / 1000;
}

const weekFrom = (now) => dayOf(now, -6);
const farFrom = (now) => dayOf(now, -90);

/** The stretches in which nobody did anything, long enough to be left out. What only waits is no work. */
function gapsOf(tasks, now, idle) {
  const done = tasks.flatMap(({ parts, marks }) => [...parts, ...marks.map(({ at }) => [at, at])]), gaps = [];
  let from = farFrom(now);
  for (const [start, end] of [...united(done), [now, now]]) {
    if (start - from >= idle) gaps.push({ from, to: start });
    from = Math.max(from, end);
  }
  return gaps;
}

/** Time as it passes, with each gap as long as `short`. */
function passing(gaps, now, short) {
  const ends = [], sums = [];
  let left = 0;
  for (const { from, to } of gaps) {
    left += to - from - short;
    ends.push(to);
    sums.push(left);
  }
  return (t) => {
    let low = 0, high = ends.length;
    while (low < high) { const middle = (low + high) >> 1; if (ends[middle] <= t) low = middle + 1; else high = middle; }
    const at = Math.min(t, now), out = sums[low - 1] || 0, gap = gaps[low];
    return gap && at > gap.from ? gap.from - out + ((at - gap.from) / (gap.to - gap.from)) * short : at - out;
  };
}

/** For each span, how far along its page a time is. A longer one never shows less than a shorter one. */
function scalesOf(now, gaps, year) {
  let oldest = now;
  const scales = SPANS.map((days, span) => {
    const pass = passing(gaps[span], now, idleIn(span) / 6), end = pass(now), from = [todayFrom(now), dayOf(now, -2), weekFrom(now), dayOf(now, 1 - SPANS[MONTH])][span - TODAY];
    const all = Math.max(from ? end - pass(from) : days * DAY, end - pass(oldest));
    oldest = timeWhere(pass, end - all, now);
    return (t) => 1 - (end - pass(t)) / all;
  });
  return [...scales, (t) => Math.min((t - year) / (now - year), 1)];
}
/** When something that only grows with time comes to a value. */
function timeWhere(of, value, now) {
  let low = farFrom(now), high = now;
  for (let i = 0; i < 32; i++) {
    const middle = (low + high) / 2;
    if (of(middle) < value) low = middle; else high = middle;
  }
  return high;
}
