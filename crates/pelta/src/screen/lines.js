const MINUTE = 60, HOUR = 60 * MINUTE, DAY = 24 * HOUR, WEEK = 7 * DAY;
/** About what a page holds. With more, what belongs together shares a line. */
const ROOM = 20;
const LIVE = 20 * MINUTE, LONG_REST = 2 * WEEK;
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
  const tasks = work.tasks.map((task) => {
    const last = task.parts.at(-1)[1], left = task.state === 'open' && last < weekFrom(now), state = left ? 'left' : task.state;
    const live = (state === 'open' || state === 'direct') && (task.working || now - last <= LIVE);
    const parts = live ? [...task.parts.slice(0, -1), [task.parts.at(-1)[0], now]] : task.parts;
    const job = task.of && (task.person ? mates.get(task.person) : project.told).work.find((some) => some.id === task.of);
    const one = { ...task, job, tone: isTogether() ? `person ${task.person || ''}` : task.agent, people: [task.person || ''], project, state, parts, last, live, start: parts[0][0], end: live || state === 'open' ? now : last, marks: [] };
    if (state === 'merged') one.marks.push({ at: last, kind: 'done', text: task.title });
    if (state === 'dropped') one.marks.push({ at: last, kind: 'drop', text: task.title, why: task.why });
    for (const [at, names] of task.failures) one.marks.push({ at, kind: 'fail', text: names.join(', ') });
    return one.person && !isTogether() ? null : one;
  });
  for (const release of work.releases) tasks[release.task]?.marks.push({ at: release.at, kind: 'ship', text: release.name });
  return tasks.filter(Boolean);
}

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
const newest = (some) => Math.max(0, ...some.map((one) => one.last));

/** Every task is a row of its own, in the order they began, so that rows come and go at the ends and never change places. */
function groupsOf(projects, by, now) {
  const groups = new Map();
  for (const project of projects) {
    const all = tasksOf(project, now).filter((task) => task.end >= farFrom(now)), tasks = by === 'project' && isTogether() ? joined(all) : all;
    for (const [key, some] of Map.groupBy(tasks, (task) => (by === 'project' ? project.folder : ownerOf(task)))) {
      const group = groups.get(key) || { key, by, project: by === 'project' ? project : null, owner: by === 'agent' ? key : null, sections: [] };
      for (const [name, own] of Map.groupBy(some, (task) => (by === 'project' ? task.topic : project.name))) group.sections.push({ key: `${key}|${project.folder}|${name}`, name, tasks: own.sort((a, b) => b.start - a.start) });
      groups.set(key, group);
    }
  }
  const made = [...groups.values()].map((group) => ({
    ...group, isNamed: group.sections.some(({ name }) => name), last: newest(group.sections.flatMap(({ tasks }) => tasks)), sections: group.sections.sort((a, b) => newest(b.tasks) - newest(a.tasks)),
  }));
  return sideBySide(made.sort((a, b) => b.last - a.last));
}

/** Puts what is in view on about as many lines as a page holds: a line for each task while they fit, then for each topic, the largest first, then for each project. What needs someone keeps a line of its own. */
function laidOut(all, isInView, isOpened) {
  const groups = all.map((group) => ({
    ...group, isLine: false, sections: group.sections.map((section) => ({ ...section, isLine: false, isUnfolded: state.unfolded.has(section.key), tasks: section.tasks.filter(isInView) })).filter(({ tasks }) => tasks.length),
  })).filter(({ sections }) => sections.length);
  const isAlone = (task) => needsMe(task) || statusOf(task) === 'issue';
  const rows = ({ tasks, isLine, isUnfolded }) => (isUnfolded ? 1 : isLine ? 1 + tasks.filter(isAlone).length : tasks.length);
  const tall = (group) => (group.isLine ? 1 : group.sections.reduce((sum, section) => sum + rows(section), 0));
  const isFull = () => groups.reduce((sum, group) => sum + tall(group), 0) > ROOM;
  const shared = ({ tasks, isUnfolded }) => (isUnfolded ? 0 : tasks.filter((task) => !isAlone(task)).length);
  for (const section of groups.flatMap(({ sections }) => sections).filter((one) => shared(one) > 1).sort((a, b) => shared(b) - shared(a))) {
    if (!isFull()) break;
    section.isLine = true;
  }
  if (!isOpened) for (const group of [...groups].sort((a, b) => tall(b) - tall(a))) {
    if (!isFull()) break;
    group.isLine = tall(group) > 1;
  }
  return groups.map((group) => ({ ...group, isNamed: group.sections.some(({ name }) => name), sections: group.sections.map((section) => ({ ...section, alone: section.isLine && !section.isUnfolded ? section.tasks.filter(isAlone) : [], tasks: section.isLine ? section.tasks.filter((task) => !isAlone(task)) : section.tasks })) }));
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
    return { key: one.key, by, project: one.project, owner: by === 'agent' ? one.key : null, last, task: { ...task, year: true, since: live ? days[0] : null } };
  });
  return sideBySide(made.sort((a, b) => b.last - a.last || b.task.start - a.task.start));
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
