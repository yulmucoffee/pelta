const MINUTE = 60, HOUR = 60 * MINUTE, DAY = 24 * HOUR, WEEK = 7 * DAY;
const LIVE = 20 * MINUTE, REST = 2 * HOUR, LONG_REST = 2 * WEEK, IDLE = 6 * HOUR;
const HOURS = 0, TODAY = 1, DAYS = 2, WEEKS = 3, MONTH = 4, YEAR = 5;
const SPANS = [1 / 4, 1, 3, 7, 30];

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
    return [{ ...task, n, job, parts, marks, tone: task.person ? `person ${task.person}` : task.agent, people: [task.person || ''], project, state, last, live, start: parts[0][0] }];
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
      ...first, works, parts, marks: works.flatMap((task) => task.marks), title: (works.length > 1 && works.find((task) => task.pull?.title)?.pull.title) || first.title, people: [...new Set(works.flatMap((task) => task.people))],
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
    const isIn = (at) => at >= start && (i === stretches.length - 1 || at <= end), own = { ...task, start, parts: task.parts.filter(([from]) => isIn(from)), marks: task.marks.filter(({ at }) => isIn(at)) };
    return i === stretches.length - 1 ? own : { ...own, id: `${task.id} ${start}`, end, last: end, live: false, asks: false, place: 'done' };
  });
}
function allTasks(projects, now) {
  return projects.flatMap((project) => {
    const all = tasksOf(project, now), tasks = (isTogether() ? joined(all) : all).flatMap((task) => stretched(placed(task, now))).filter((task) => task.end >= farFrom(now));
    const drawn = new Map(tasks.flatMap((task) => (task.works || [task]).map(({ n }) => [n, task])));
    for (const task of tasks) { task.from = drawn.get(task.from); task.left = task.from?.end; }
    return tasks;
  });
}

/** What only landed then, with the rest of what landed with it, was not under way beside it. */
const isWith = (one, other) => one.start === one.end && one.start === other.start && one.end === other.end;
/** As many lines as there were tasks at once, with what took a moment taken for the while it surely took. One that is over leaves its line to the next: to what was begun from it, or to the first after it. */
function lanesOf(project, tasks) {
  const lanes = [];
  for (const task of tasks.toSorted((a, b) => a.start - b.start || a.end - b.end)) {
    const free = lanes.filter((lane) => Math.max(lane.at(-1).end, lane.at(-1).start + LIVE) <= task.start || isWith(task, lane.at(-1))), isFrom = (lane) => lane.at(-1) === task.from;
    const lane = free.find(isFrom) || free.toSorted((a, b) => b.at(-1).end - a.at(-1).end)[0];
    if (lane) lane.push(task); else lanes.push([task]);
  }
  // By what goes on now alone, so that a line keeps its place in every span.
  const waits = ({ live, place }) => (live ? 0 : place === 'done' ? 2 : 1), topics = Map.groupBy(lanes.map((lane) => lane.at(-1)), (task) => (waits(task) === 2 ? task : task.topic || task));
  const placeOf = (lane) => { const task = lane.at(-1), beside = [...topics.values()].find((some) => some.includes(task)); return [Math.min(...beside.map(waits)), waits(task) === 2 ? -task.end : Math.min(...beside.map(({ start }) => start)), waits(task), task.start, task.n]; };
  return lanes.map((items) => ({ items, place: placeOf(items) })).sort((a, b) => a.place.map((at, i) => at - b.place[i]).find(Boolean) || 0).map(({ items }, i) => ({ key: `line ${project.folder}|${i}`, items }));
}

const most = (names) => [...Map.groupBy(names, (name) => name)].sort((a, b) => b[1].length - a[1].length)[0][0];
/** A line for each part of the project. Work with less than three days between is one stretch of it. */
function topicsOf(project, tasks) {
  const topics = [...Map.groupBy(tasks, (task) => task.topic)].sort(([a, some], [b, others]) => !a - !b || Math.max(...others.map((task) => task.last)) - Math.max(...some.map((task) => task.last)));
  const stretchOf = new Map(), rows = topics.map(([topic, all]) => {
    const key = `topic ${project.folder}|${topic}`, about = (some) => ({ project, tone: most(some.map((task) => task.tone)), agent: most(some.map((task) => task.agent)), people: [...new Set(some.flatMap((task) => task.people))].sort() });
    const items = united(all.map((task) => [task.start, task.end]), 3 * DAY).map(([start, end]) => {
      const some = all.filter((task) => task.start >= start && task.start <= end), one = { ...about(some), id: `${key} ${start}`, tasks: some, start, end, parts: united(some.flatMap((task) => task.parts), REST), marks: some.flatMap((task) => task.marks), live: some.some((task) => task.live), asks: some.some((task) => task.asks) };
      for (const task of some) stretchOf.set(task, one);
      return one;
    });
    const title = topic || (project.sorting ? T.sorting : topics.length > 1 ? T.untold : T.all);
    return { key, items, topic: { ...about(all), id: key, title, tasks: all, live: items.some((one) => one.live), asks: items.some((one) => one.asks) } };
  });
  for (const one of new Set(stretchOf.values())) {
    const first = one.tasks.reduce((a, b) => (b.start < a.start ? b : a)), from = stretchOf.get(first.from);
    // The other line may go on, so it is left where the task that this began from was over.
    if (from && from !== one) { one.from = from; one.left = first.left; }
  }
  return rows;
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
function gapsOf(tasks, now) {
  const done = tasks.flatMap(({ parts, marks }) => [...parts, ...marks.map(({ at }) => [at, at])]), gaps = [];
  let from = farFrom(now);
  for (const [start, end] of [...united(done), [now, now]]) {
    if (start - from >= IDLE) gaps.push({ from, to: start });
    from = Math.max(from, end);
  }
  return gaps;
}
/** The night before today, where it was slept through and something was done since. */
const nightOf = (gaps, now) => gaps.find(({ from, to }) => from < dayOf(now, 0, 8) && to > dayOf(now) && to < now);

/** Time as it passes, with each gap as long as an hour. */
function passing(gaps, now) {
  const ends = [], sums = [];
  let left = 0;
  for (const { from, to } of gaps) {
    left += to - from - HOUR;
    ends.push(to);
    sums.push(left);
  }
  return (t) => {
    let low = 0, high = ends.length;
    while (low < high) { const middle = (low + high) >> 1; if (ends[middle] <= t) low = middle + 1; else high = middle; }
    const at = Math.min(t, now), out = sums[low - 1] || 0, gap = gaps[low];
    return gap && at > gap.from ? gap.from - out + ((at - gap.from) / (gap.to - gap.from)) * HOUR : at - out;
  };
}

/** For each span, how far along its page a time is. A longer one never shows less than a shorter one. */
function scalesOf(now, gaps, year) {
  const pass = passing(gaps, now), end = pass(now);
  let long = SPANS[HOURS] * DAY;
  const scales = [null, todayFrom(now), dayOf(now, -2), weekFrom(now), dayOf(now, 1 - SPANS[MONTH])].map((from) => {
    if (from) long = Math.max(long, end - pass(from));
    const all = long;
    return (t) => 1 - (end - pass(t)) / all;
  });
  return [...scales, (t) => Math.min((t - year) / (now - year), 1)];
}
