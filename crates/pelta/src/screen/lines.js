const MINUTE = 60, HOUR = 60 * MINUTE, DAY = 24 * HOUR, WEEK = 7 * DAY;
/** Lines of a topic, and of a project before topics without me take one each. */
const LINES = 5, MOST_LINES = 12;
const LIVE = 20 * MINUTE, REST = 2 * HOUR, LONG_REST = 2 * WEEK;
const ENDED = 5 * DAY;
/** A shorter branch than this leaves its line for too short a time to be worth a bend. */
const BRANCH = 2 * HOUR;
const TODAY = 0, MONTH = 3, YEAR = 4;
const SPANS = [1, 3, 7, 30];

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
  const work = project.work || { tasks: [], releases: [] }, mates = new Map(project.told.mates.map((mate) => [mate.name, mate]));
  const tasks = work.tasks.map((task, i) => {
    const last = task.parts.at(-1)[1], left = task.state === 'open' && last < weekFrom(now), state = left ? 'left' : task.state;
    const live = (state === 'open' || state === 'direct') && (task.working || now - last <= LIVE);
    const parts = live ? [...task.parts.slice(0, -1), [task.parts.at(-1)[0], now]] : task.parts;
    const job = task.of && (task.person ? mates.get(task.person) : project.told).work.find((some) => some.id === task.of);
    const one = { ...task, job, tone: isTogether() ? `person ${task.person || ''}` : task.agent, id: `${project.folder}|${i}`, people: [task.person || ''], project, state, parts, last, live, start: parts[0][0], end: live || state === 'open' ? now : last, marks: [] };
    if (state === 'merged') one.marks.push({ at: last, kind: 'done', text: task.title });
    if (state === 'dropped') one.marks.push({ at: last, kind: 'drop', text: task.title, why: task.why });
    for (const [at, names] of task.failures) one.marks.push({ at, kind: 'fail', text: names.join(', ') });
    return one.person && !isTogether() ? null : one;
  });
  for (const release of work.releases) tasks[release.task]?.marks.push({ at: release.at, kind: 'ship', text: release.name });
  return tasks.filter(Boolean);
}

const overlap = (a, b) => a.start < b.end && b.start < a.end;
/** What people do together is told by task: open work on the same one is one line, whoever is at it. */
function joined(tasks) {
  const made = [...Map.groupBy(tasks.filter((task) => task.state === 'open'), (task) => task.same).values()].map((some) => {
    const works = some.sort((a, b) => Boolean(a.person) - Boolean(b.person) || b.live - a.live || b.last - a.last), [first] = works, parts = [];
    for (const [from, to] of works.flatMap((task) => task.parts).sort((a, b) => a[0] - b[0])) {
      if (parts.length && from <= parts.at(-1)[1]) parts.at(-1)[1] = Math.max(parts.at(-1)[1], to); else parts.push([from, to]);
    }
    return {
      ...first, works, parts, title: (works.length > 1 && works.find((task) => task.pull?.title)?.pull.title) || first.title, people: [...new Set(works.flatMap((task) => task.people))],
      live: works.some((task) => task.live), start: parts[0][0], last: Math.max(...works.map((task) => task.last)), marks: works.flatMap((task) => task.marks),
    };
  });
  return [...tasks.filter((task) => task.state !== 'open'), ...made];
}
const isMine = (task) => task.people.includes('');
/** Mine first, then what is stuck, then what moves. When it began and not when it last moved, so that lines keep their places. */
const inOrder = (tasks) => tasks.filter((task) => task.works).sort((a, b) => isMine(b) - isMine(a) || (statusOf(b) === 'issue') - (statusOf(a) === 'issue') || b.live - a.live || b.start - a.start);

function branchesOf(tasks) {
  const branches = inOrder(tasks).slice(1), hasNames = branches.length > 0;
  branches.forEach((task, i) => { task.lane = i + 1; });
  for (const task of tasks.filter((one) => !one.works).sort((a, b) => b.end - b.start - (a.end - a.start) || b.start - a.start)) {
    if (task.end - task.start < BRANCH) continue;
    if (task.state !== 'direct' && !branches.some((other) => overlap(task, other)) && tasks.some((other) => other !== task && !branches.includes(other) && overlap(task, other))) { task.lane = 1; task.isUnderName = hasNames; branches.push(task); }
  }
  return branches;
}

const isSame = (one, other) => one?.tone === other.tone && String(one.people) === String(other.people);
function rowOf(key, tasks, now, rest = ENDED) {
  const branches = new Set(branchesOf(tasks)), stretches = [], trunk = inOrder(tasks)[0];
  for (const task of tasks) {
    task.branch = branches.has(task);
    // A branch leaves its line and comes back to it, so the line reaches at least from the one to the other.
    if (task.branch) for (const at of task.state === 'merged' ? [task.start, task.end] : [task.start]) stretches.push({ from: at, to: at, of: task.works ? trunk : task });
    else for (const [from, to] of task.parts) stretches.push({ from, to, of: task });
  }
  stretches.sort((a, b) => a.from - b.from);
  const line = [];
  let reached = null;
  for (const { from, to, of } of stretches) {
    const last = line.at(-1);
    if (reached && from > reached.to && from - reached.to <= rest) {
      const wasShort = from - reached.to <= REST;
      if (wasShort && isSame(last?.of, of) && !last.rest) last.to = from;
      else line.push({ from: reached.to, to: from, of: reached.of, rest: !wasShort });
    }
    const open = line.at(-1);
    if (open && !open.rest && isSame(open.of, of) && from <= open.to) open.to = Math.max(open.to, to);
    else line.push({ from, to, of });
    if (!reached || to >= reached.to) reached = { to, of };
  }
  const waits = tasks.some((task) => task.state === 'open' && !task.branch);
  if (waits && reached.to < now) line.push({ from: reached.to, to: now, of: reached.of, rest: true });
  const newestFirst = [...tasks].sort((a, b) => b.last - a.last);
  return { key, tasks: newestFirst, line, branches: [...branches], last: newestFirst[0].last, start: Math.min(...tasks.map((task) => task.start)), end: Math.max(...tasks.map((task) => task.end)) };
}

function rowsOf(tasks, now) {
  const topics = [...Map.groupBy(tasks, (task) => task.topic)].map(([topic, some]) => ({ key: `${some[0].project.folder}|${topic}|${some[0].by || ''}`, some, open: inOrder(some) }));
  const isLong = !state.open && topics.reduce((sum, { open }) => sum + Math.min(open.length, LINES), 0) > MOST_LINES;
  const rows = topics.map(({ key, some, open }) => {
    const most = isLong && !open.some(isMine) ? 1 : LINES, isFolded = open.length > most + 1, left = isFolded && !state.unfolded.has(key) ? new Set(open.slice(most)) : new Set();
    return { ...rowOf(key, some.filter((task) => !left.has(task)), now), isFolded, left: left.size };
  });
  const weight = (row) => row.last + (row.end === now ? DAY : 0);
  return rows.sort((a, b) => weight(b) - weight(a));
}

const wholeOf = (tasks, now) => rowOf(`${tasks[0].project.folder}|all|${tasks[0].by}`, tasks.map((task) => ({ ...task })), now);
const newest = (some) => Math.max(0, ...some.map((one) => one.last));

function groupsOf(projects, by, now) {
  const groups = new Map();
  for (const project of projects) {
    const tasks = tasksOf(project, now).filter((task) => task.end >= farFrom(now));
    const keys = by === 'project' ? [project.folder] : [...new Set(tasks.map(ownerOf))];
    for (const key of keys) {
      const some = by === 'project' ? (isTogether() ? joined(tasks) : tasks) : tasks.filter((task) => ownerOf(task) === key).map((task) => ({ ...task, by: key || 'me' }));
      if (!some.length) continue;
      const group = groups.get(key) || { key, by, project: by === 'project' ? project : null, owner: by === 'agent' ? key : null, parts: [] };
      group.parts.push(some);
      groups.set(key, group);
    }
  }
  const made = [...groups.values()].map((group) => {
    const parts = group.parts.sort((a, b) => newest(b) - newest(a));
    return { ...group, last: newest(parts.flat()), rows: parts.flatMap((tasks) => rowsOf(tasks, now)), whole: parts.map((tasks) => wholeOf(tasks, now)) };
  });
  return sideBySide(made.sort((a, b) => b.last - a.last));
}

function sideBySide(groups) {
  const made = [];
  for (const group of groups) {
    if (made.includes(group)) continue;
    const beside = group.project?.told?.beside || [];
    made.push(group, ...groups.filter((other) => !made.includes(other) && other !== group && (beside.includes(other.project?.told?.desk) || other.project?.told?.beside.includes(group.project?.told?.desk))));
  }
  return made;
}

function yearsOf(projects, by, now) {
  const from = yearFrom(now), found = new Map();
  for (const project of projects) {
    for (const [hour, agent, n] of project.work?.hours || []) {
      const at = hour * HOUR;
      if (at < from) continue;
      const key = by === 'project' ? project.folder : isTogether() ? 'person ' : agent;
      const one = found.get(key) || { key, by, project: by === 'project' ? project : null, days: new Set(), agents: new Map(), weeks: [] };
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
    const task = { tone: isTogether() ? 'person ' : agent, people: [''], id: `year ${one.key}`, project: one.project, agent, parts, start: days[0], last, end: parts.at(-1)[1], state: 'direct', marks: [] };
    const row = { ...rowOf(task.id, [task], now, Infinity), year: true, since: live ? days[0] : null };
    return { key: one.key, by, project: one.project, owner: by === 'agent' ? one.key : null, last, rows: [row] };
  });
  return sideBySide(made.sort((a, b) => b.last - a.last || b.rows[0].start - a.rows[0].start));
}

function yearFrom(now) {
  const at = new Date(now * 1000);
  return new Date(at.getFullYear(), at.getMonth() - 11, 1).getTime() / 1000;
}

const weekFrom = (now) => dayOf(now, -6);
const farFrom = (now) => dayOf(now, -90);

function workedHours(projects) {
  const worked = new Set();
  for (const project of projects) for (const [hour] of project.work?.hours || []) worked.add(hour);
  return worked;
}
function isNight(at, worked) {
  const hour = new Date(at * 1000).getHours();
  return (hour < 8 || hour >= 22) && !worked.has(Math.floor(at / HOUR));
}
function nightOf(now, projects) {
  const worked = workedHours(projects), nights = [];
  for (let at = todayFrom(now); at < now; at += HOUR) if (isNight(at, worked)) nights.push((at + Math.min(at + HOUR, now)) / 2);
  return nights.length > 2 ? nights[Math.floor(nights.length / 2)] : null;
}

function todayScale(now, projects) {
  const first = farFrom(now), evening = todayFrom(now), midnight = dayOf(now), worked = workedHours(projects);
  const edges = [first], sums = [0];
  for (let at = first; at < now; at += HOUR) {
    const until = Math.min(at + HOUR, now);
    edges.push(until);
    sums.push(sums.at(-1) + ((until - at) / HOUR) * (isNight(at, worked) ? 0.15 : at >= evening && at < midnight ? 0.45 : 1));
  }
  const sum = (t) => {
    if (t < first) return (t - first) / HOUR;
    const i = Math.min(Math.floor((t - first) / HOUR), edges.length - 2);
    return mix(sums[i], sums[i + 1], clamp((t - edges[i]) / (edges[i + 1] - edges[i]), 0, 1));
  };
  const from = sum(todayFrom(now)), all = sums.at(-1) - from;
  return (t) => (sum(t) - from) / all;
}

const evenScale = (from, now) => (t) => Math.min((t - from) / (now - from), 1);

const scalesOf = (now, projects) => [
  todayScale(now, projects), evenScale(dayOf(now, -2), now), evenScale(weekFrom(now), now), evenScale(dayOf(now, 1 - SPANS[MONTH]), now), evenScale(yearFrom(now), now),
];
