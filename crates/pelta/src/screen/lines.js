// What the timeline draws, worked out from the records: lines, the rows they sit on, and the time scales.
const MINUTE = 60, HOUR = 60 * MINUTE, DAY = 24 * HOUR, WEEK = 7 * DAY;
const LIVE = 20 * MINUTE, REST = 2 * HOUR, LONG_REST = 2 * WEEK;
const TODAY = 0, YEAR = 3;
/** How many days before today can be looked at one by one. */
const DAYS_BACK = 6;

const clamp = (value, low, high) => Math.min(Math.max(value, low), high);
const mix = (a, b, k) => a + (b - a) * k;
const own = (words, key) => (Object.hasOwn(words, key) ? words[key] : undefined);

function dayOf(t, days = 0, hours = 0) {
  const at = new Date(t * 1000);
  return new Date(at.getFullYear(), at.getMonth(), at.getDate() + days, hours).getTime() / 1000;
}
/** Evening work belongs to the next day, so today begins the evening before. */
const todayFrom = (now) => dayOf(now, -1, new Date(now * 1000).getHours() < 12 ? 12 : 18);

/** One line is one goal. A line is live while its last commit is minutes old. */
function linesOf(project, now) {
  const work = project.work || { lines: [], releases: [] };
  const lines = work.lines.map((line, i) => {
    const last = line.parts.at(-1)[1], live = line.state !== 'merged' && now - last <= LIVE;
    return {
      id: `${project.folder}|${i}`, project, agent: line.agent, title: line.title, state: line.state, tasks: line.tasks,
      parts: live ? [...line.parts.slice(0, -1), [line.parts.at(-1)[0], now]] : line.parts,
      last, live, end: live || line.state === 'open' ? now : last, marks: [],
    };
  });
  work.lines.forEach((line, i) => {
    if (!line.from) return;
    const [source, at] = line.from;
    lines[i].from = { line: lines[source], at };
  });
  for (const line of lines) {
    line.start = Math.min(line.parts[0][0], line.from ? line.from.at : Infinity);
    if (line.state === 'merged') line.marks.push({ at: line.last, kind: 'done', text: line.title });
  }
  for (const release of work.releases) lines[release.line]?.marks.push({ at: release.at, kind: 'ship', text: release.name });
  return lines;
}

/** The newest goal is on top. What ended before `shared` shares rows, so a week needs no more of them than a day. */
function rowsOf(lines, now, shared = todayFrom(now)) {
  const rows = [];
  const weight = (line) => line.last + (line.end === now && now - line.last < DAY ? DAY : 0);
  const goals = [...lines].sort((a, b) => weight(b) - weight(a));
  for (const line of goals) {
    let best = null;
    if (line.last < shared) {
      for (const row of rows) {
        const next = Math.min(...row.map((other) => other.start));
        if (next - line.end > REST / 4 && (!best || next < best.next)) best = { row, next };
      }
    }
    if (best) best.row.push(line); else rows.push([line]);
  }
  // A source right under what began from it: the bend between them crosses nothing.
  for (let i = 0; i < rows.length; i++) {
    const from = rows[i][0].from?.line, at = from ? rows.findIndex((row) => row.includes(from)) : -1;
    if (at > i + 1) rows.splice(i + 1, 0, ...rows.splice(at, 1));
  }
  return rows;
}

const rowsIn = (parts) => ({ rows: parts.flat(), newest: parts.map(([first]) => first) });

/** The last work on a line in the day that starts at `from`, or nothing. */
function lastIn(line, from) {
  const until = dayOf(from, 1), part = line.parts.findLast(([start, end]) => start < until && end >= from);
  return part && Math.min(part[1], until);
}

/** The goals of the last week, by project or by agent. With a day, only what was worked on that day, each on a row of its own. */
function groupsOf(projects, by, now, day) {
  const groups = new Map();
  for (const project of projects) {
    const lines = linesOf(project, now).filter((line) => (day ? lastIn(line, day) : line.end >= dayOf(now, -6)));
    const keys = by === 'project' ? [project.folder] : [...new Set(lines.map((line) => line.agent))];
    for (const key of keys) {
      const some = by === 'project' ? lines : lines.filter((line) => line.agent === key);
      if (!some.length) continue;
      const group = groups.get(key) || { key, by, project: by === 'project' ? project : null, agent: by === 'agent' ? key : null, parts: [] };
      group.parts.push(some);
      groups.set(key, group);
    }
  }
  const newest = (lines) => Math.max(0, ...lines.map((line) => (day ? lastIn(line, day) : line.last)));
  const made = [...groups.values()].map((group) => {
    const parts = group.parts.sort((a, b) => newest(b) - newest(a));
    return { ...group, last: newest(parts.flat()), ...rowsIn(parts.map((lines) => rowsOf(lines, now, day ? 0 : undefined))) };
  });
  return made.sort((a, b) => b.last - a.last);
}

/** One line for each project or agent, for as long as it was worked on in the last year. */
function yearsOf(projects, by, now) {
  const from = yearFrom(now), found = new Map();
  for (const project of projects) {
    for (const [hour, agent, n] of project.work?.hours || []) {
      const at = hour * HOUR;
      if (at < from) continue;
      const key = by === 'project' ? project.folder : agent;
      const one = found.get(key) || { key, by, project: by === 'project' ? project : null, days: new Set(), agents: new Map(), weeks: [] };
      one.days.add(dayOf(at));
      one.agents.set(agent, (one.agents.get(agent) || 0) + n);
      found.set(key, one);
    }
  }
  return [...found.values()].map((one) => {
    const days = [...one.days].sort((a, b) => a - b), parts = [];
    for (const day of days) {
      const last = parts.at(-1);
      if (last && day - last[1] <= LONG_REST) last[1] = day + DAY; else parts.push([day, day + DAY]);
    }
    const last = days.at(-1), live = last >= dayOf(now, -1);
    parts.at(-1)[1] = live ? now : Math.min(last + DAY, now);
    const agent = [...one.agents].sort((a, b) => b[1] - a[1])[0][0];
    const line = { id: `year ${one.key}`, project: one.project, agent, parts, start: days[0], last, end: parts.at(-1)[1], state: 'direct', marks: [], year: true, since: live ? days[0] : null };
    return { key: one.key, by, project: one.project, agent: by === 'agent' ? one.key : null, last, rows: [[line]] };
  }).sort((a, b) => b.last - a.last || b.rows[0][0].start - a.rows[0][0].start);
}

function yearFrom(now) {
  const at = new Date(now * 1000);
  return new Date(at.getFullYear(), at.getMonth() - 11, 1).getTime() / 1000;
}

function workedHours(projects) {
  const worked = new Set();
  for (const project of projects) for (const [hour] of project.work?.hours || []) worked.add(hour);
  return worked;
}

/** How far a time is from the left edge, where the end is 1. Hours of the night nobody worked in are narrow. */
function dayScale(from, end, worked, evening = from) {
  const edges = [from], sums = [0], nights = [];
  for (let at = from; at < end; at += HOUR) {
    const hour = new Date(at * 1000).getHours(), night = (hour < 8 || hour >= 22) && !worked.has(Math.floor(at / HOUR));
    const until = Math.min(at + HOUR, end);
    if (night) nights.push((at + until) / 2);
    edges.push(until);
    sums.push(sums.at(-1) + ((until - at) / HOUR) * (night ? 0.15 : at < evening ? 0.45 : 1));
  }
  const all = sums.at(-1);
  const at = (t) => {
    if (t <= from) return ((t - from) / HOUR) * 0.45 / all;
    if (t >= end) return 1 + ((t - end) / HOUR) * 0.45 / all;
    const i = Math.min(Math.floor((t - from) / HOUR), edges.length - 2);
    return mix(sums[i], sums[i + 1], clamp((t - edges[i]) / (edges[i + 1] - edges[i]), 0, 1)) / all;
  };
  return { from, at, nights };
}

function evenScale(from, now) {
  return { from, at: (t) => Math.min((t - from) / (now - from), 1) };
}

/** Today, then each day before it. */
function daysOf(now, projects) {
  const worked = workedHours(projects), before = Array.from({ length: DAYS_BACK }, (_, i) => dayScale(dayOf(now, -1 - i), dayOf(now, -i), worked));
  return [dayScale(todayFrom(now), now, worked, dayOf(now)), ...before];
}

const scalesOf = (now, days) => [
  days[0], evenScale(dayOf(now, -2), now), evenScale(dayOf(now, -6), now), evenScale(yearFrom(now), now),
];
