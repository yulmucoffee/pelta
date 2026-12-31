const MINUTE = 60, HOUR = 60 * MINUTE, DAY = 24 * HOUR, WEEK = 7 * DAY;
/** About what a page holds. With more, the longest of each day stand for it. */
const ROOM = 20, LEAST = 3;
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
  const mates = new Map(project.told.mates.map((mate) => [mate.name, mate]));
  return (project.work?.tasks || []).filter((task) => !task.person || isTogether()).map((task) => {
    const last = task.parts.at(-1)[1], state = task.state === 'open' && last < weekFrom(now) ? 'left' : task.state;
    const live = (state === 'open' || state === 'direct') && (task.working || now - last <= LIVE);
    const job = task.of && (task.person ? mates.get(task.person) : project.told).work.find((some) => some.id === task.of);
    return { ...task, job, tone: isTogether() ? `person ${task.person || ''}` : task.agent, people: [task.person || ''], project, state, last, live, start: task.parts[0][0] };
  });
}

/** What people do together is told by task: open work on the same one is one line, whoever is at it. */
function joined(tasks) {
  const made = [...Map.groupBy(tasks.filter((task) => task.state === 'open'), (task) => task.same).values()].map((some) => {
    const works = some.sort((a, b) => Boolean(a.person) - Boolean(b.person) || b.live - a.live || b.last - a.last), [first] = works;
    return {
      ...first, works, title: (works.length > 1 && works.find((task) => task.pull?.title)?.pull.title) || first.title, people: [...new Set(works.flatMap((task) => task.people))],
      live: works.some((task) => task.live), start: Math.min(...works.map((task) => task.start)), last: Math.max(...works.map((task) => task.last)),
    };
  });
  return [...tasks.filter((task) => task.state !== 'open'), ...made];
}

/** Where a task stands on the page, where its line ends and what is there. */
function placed(task, now) {
  const status = statusOf(task), isDone = ['merged', 'dropped', 'reverted'].includes(task.state) || (task.state === 'direct' && !task.live);
  if (isDone) return { ...task, place: 'done', end: task.last, mark: ['dropped', 'reverted'].includes(task.state) ? 'drop' : 'done' };
  if (needsMe(task)) return { ...task, place: 'asks', end: Math.max(task.last, status === 'issue' ? failedAt(task) : 0), mark: status === 'issue' ? 'fail' : 'ask' };
  if (status === 'working') return { ...task, place: 'working', end: now };
  return { ...task, place: task.state === 'open' && task.last >= todayFrom(now) ? 'working' : 'stopped', end: task.last };
}
const allTasks = (projects, now) => projects.flatMap((project) => { const all = tasksOf(project, now); return isTogether() ? joined(all) : all; }).map((task) => placed(task, now)).filter((task) => task.end >= farFrom(now));

/** What needs someone, then what is under way where the page ends, then what is done: by day, or by week when there are many days. */
function sectionsOf(tasks, isInView, isEndInView, isNow, span) {
  const of = (place) => tasks.filter((task) => task.place === place);
  const asks = of('asks').sort((a, b) => ASKED.indexOf(statusOf(a)) - ASKED.indexOf(statusOf(b)) || b.last - a.last);
  const working = [...of('working').filter((task) => isNow || isInView(task)), ...of('done').filter((task) => isInView(task) && !isEndInView(task))].sort((a, b) => b.start - a.start);
  const done = of('done').filter((task) => isInView(task) && isEndInView(task)).sort((a, b) => b.end - a.end);
  const dateOf = ({ end }) => (span === TODAY ? 0 : span === MONTH ? mondayOf(end) : dayOf(end)), dates = Map.groupBy(done, dateOf);
  const most = done.length > ROOM ? Math.max(LEAST, Math.floor(ROOM / dates.size)) : ROOM;
  return [cut('asks', asks, Infinity), cut('working', working, ROOM), ...[...dates].map(([date, some]) => ({ ...cut(`done ${date}`, some, most), date }))].filter((section) => section.tasks.length);
}
/** Of too many, those that took the longest, in the order they had. */
function cut(key, tasks, most) {
  const over = tasks.length - most, isFolded = over > 1 && !state.unfolded.has(key);
  const longest = isFolded && new Set([...tasks].sort((a, b) => b.end - b.start - (a.end - a.start)).slice(0, most));
  return { key, tasks: isFolded ? tasks.filter((task) => longest.has(task)) : tasks, over: over > 1 ? over : 0, isFolded };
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
    const task = { tone: isTogether() ? 'person ' : agent, people: [''], id: `year ${one.key}`, project: one.project, agent, parts, start: days[0], last, end: parts.at(-1)[1], state: 'direct' };
    return { ...task, year: true, since: live ? days[0] : null };
  });
  return made.sort((a, b) => b.last - a.last || b.start - a.start);
}

function yearFrom(now) {
  const at = new Date(now * 1000);
  return new Date(at.getFullYear(), at.getMonth() - 11, 1).getTime() / 1000;
}

const weekFrom = (now) => dayOf(now, -6);
const farFrom = (now) => dayOf(now, -90);

const mondayOf = (t) => dayOf(t, -((new Date(t * 1000).getDay() + 6) % 7));

function workedHours(projects) {
  const worked = new Set();
  for (const { work } of projects) {
    for (const [hour] of work?.hours || []) worked.add(hour);
    for (const [from, to] of (work?.tasks || []).flatMap((task) => task.parts)) for (let hour = Math.floor(from / HOUR); hour * HOUR <= to; hour++) worked.add(hour);
  }
  return worked;
}
/** The first hour of a day that someone worked in. */
function beganAt(day, worked) {
  for (let hour = 0; hour < 24; hour++) if (worked.has(Math.floor(dayOf(day, 0, hour) / HOUR))) return dayOf(day, 0, hour);
  return null;
}

/** Hours nobody worked in take next to no room, however many they are, so that lines are long. */
const FIRST_IDLE = 0.25, IDLE = 0.002;
function workSum(now, worked) {
  const first = farFrom(now), edges = [first], sums = [0];
  let wasIdle = false;
  for (let at = first; at < now; at += HOUR) {
    const until = Math.min(at + HOUR, now), isIdle = !worked.has(Math.floor(at / HOUR));
    edges.push(until);
    sums.push(sums.at(-1) + ((until - at) / HOUR) * (isIdle ? (wasIdle ? IDLE : FIRST_IDLE) : 1));
    wasIdle = isIdle;
  }
  return (t) => {
    if (t < first) return (t - first) / HOUR;
    const i = Math.min(Math.floor((t - first) / HOUR), edges.length - 2);
    return mix(sums[i], sums[i + 1], clamp((t - edges[i]) / (edges[i + 1] - edges[i]), 0, 1));
  };
}
/** What each span has to hold when it ends at `end`, so that a page is full of its own days and no others. */
const roomsOf = (sum, end) => SPANS.map((days, span) => sum(end) - sum(span === TODAY ? todayFrom(end - MINUTE) : dayOf(end - MINUTE, 1 - days)));
const yearScale = (now) => (t) => Math.min((t - yearFrom(now)) / (now - yearFrom(now)), 1);
