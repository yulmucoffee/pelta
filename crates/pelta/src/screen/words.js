const KO = navigator.language.startsWith('ko');
const nameOfFile = (file) => file.split('/').at(-1);
const edited = (files, many) => (files.length === 1 ? nameOfFile(files[0]) : many(files.length));
/** What is written under a mark, and what is told of it when it is pointed at. */
const stepOf = (label, kind, what) => ({ label: kind === 'commit' ? what[0] ?? '' : label, text: [label, ...(kind === 'edit' ? (what.length > 1 ? what.map(nameOfFile) : []) : what)].join('\n') });
const T = KO ? {
  clear: '확인할 일이 없어요', connected: '연결됐어요', first: '에이전트가 저장소에서 일하면 여기에 보여요',
  asks: Object.fromEntries(Object.entries({ blocked: '막힌 곳을 풀까요?', failed: '검사를 고칠까요?', conflict: '충돌을 풀까요?', changes: '고칠까요?', review: '검토할까요?', merge: '병합할까요?' }).map(([what, ask]) => [what, (hasMore, isSentence) => (hasMore && !isSentence ? `부터 ${ask}` : hasMore ? `, 이것부터 ${ask}` : `, ${ask}`)])),
  next: { name: '다음', issue: '문제 풀기', changes: '수정', review: '검토', merge: '병합' }, untold: '그 밖', all: '모든 작업', sorting: '주제로 나누는 중', gap: (s) => (s < 2 * 3600 ? `${Math.round(s / 60)}m` : s < 48 * 3600 ? `${Math.round(s / 3600)}h` : `${Math.round(s / 86400)}d`),
  which: '어떤 프로젝트를 볼까요?', start: '시작', hide: '숨기기', show: '다시 보기', tasks: (n) => `끝난 작업 ${n}개`, stopped: (n) => `멈춘 작업 ${n}개`, hidden: (n) => `숨긴 프로젝트 ${n}개`, projects: '화면에 보일 프로젝트', plugin: '플러그인으로 연결됨',
  waits: { working: '작업 중', issue: '이슈', changes: '수정 요청', review: '검토 중', merge: '병합 대기', idle: '대기' },
  checks: (names) => `검사 실패: ${names}`, step: (kind, what = []) => stepOf({ edit: `${edited(what, (n) => `파일 ${n}개`)} 고침`, commit: '커밋', pass: '검사 통과', fail: '검사 실패' }[kind], kind, what), conflict: '메인과 충돌', fold: (n) => `${n}개 더`, people: (names, n) => names + (n ? ` 외 ${n}명` : ''), passed: '통과', failed: '실패',
  learned: '배운 것', kinds: { rule: '규칙', fix: '까닭', 'dead-end': '안 되는 방법' },
  settings: '설정', back: '뒤로', shut: '닫기',
  together: '협업 보기', span: '기간', spans: ['1시간', '3시간', '6시간', '1일', '3일', '1주', '1개월', '1년'], today: '오늘', before: '이전', after: '다음',
  toNow: '지금 ›', now: (t) => `지금 ${t}`, yesterday: '어제',
  work: { merged: '병합됨', open: '병합 전', dropped: '병합하지 않고 닫음', reverted: '되돌림' }, me: '나', others: (n) => ` 외 ${n}개`,
  release: (name) => `${name} 배포`, since: (t) => `${t}부터`, until: (t) => `${t}까지`,
  log: '로그', more: (n) => `${n}개 더 보기`, less: '접기', nothing: '이 기간에는 작업이 없어요',
  agents: '에이전트',
  undrawn: (names) => `${names || '화면'}: 그리지 못했어요.`,
  gone: '화면이 끝났어요. 터미널에서 pelta show를 다시 실행하세요.',
} : {
  clear: 'Nothing needs you', connected: 'Connected', first: 'What your agents do in a repository shows here',
  asks: Object.fromEntries(Object.entries({ blocked: 'unblock', failed: 'fix its checks', conflict: 'resolve its conflict', changes: 'change it', review: 'review it', merge: 'merge it' }).map(([what, ask]) => [what, (hasMore) => `: ${ask}${hasMore ? ' first' : ''}?`])),
  next: { name: 'Next', issue: 'Unblock', changes: 'Change', review: 'Review', merge: 'Merge' }, untold: 'Other', all: 'All work', sorting: 'Sorting by topic', gap: (s) => (s < 2 * 3600 ? `${Math.round(s / 60)}m` : s < 48 * 3600 ? `${Math.round(s / 3600)}h` : `${Math.round(s / 86400)}d`),
  which: 'Which projects do you want to see?', start: 'Start', hide: 'Hide', show: 'Show again', tasks: (n) => `${n} finished tasks`, stopped: (n) => `${n} stopped ${n === 1 ? 'task' : 'tasks'}`, hidden: (n) => `${n} hidden ${n === 1 ? 'project' : 'projects'}`, projects: 'Projects on this screen', plugin: 'Connected by its plugin',
  waits: { working: 'Working', issue: 'Issue', changes: 'Changes requested', review: 'In review', merge: 'Ready to merge', idle: 'Idle' },
  checks: (names) => `Checks failed: ${names}`, step: (kind, what = []) => stepOf({ edit: `Edited ${edited(what, (n) => `${n} files`)}`, commit: 'Commit', pass: 'Checks passed', fail: 'Checks failed' }[kind], kind, what), conflict: 'Conflicts with main', fold: (n) => `${n} more`, people: (names, n) => names + (n ? ` and ${n} more` : ''), passed: 'passed', failed: 'failed',
  learned: 'Learned', kinds: { rule: 'Rule', fix: 'Cause', 'dead-end': 'Dead end' },
  settings: 'Settings', back: 'Back', shut: 'Close',
  together: 'Together', span: 'Span', spans: ['1 hour', '3 hours', '6 hours', '1 day', '3 days', '1 week', '1 month', '1 year'], today: 'Today', before: 'Earlier', after: 'Later',
  toNow: 'Now ›', now: (t) => `Now ${t}`, yesterday: 'Yesterday',
  work: { merged: 'Merged', open: 'Not merged', dropped: 'Closed without merging', reverted: 'Reverted' }, me: 'You', others: (n) => ` and ${n} more`,
  release: (name) => `Released ${name}`, since: (t) => `Since ${t}`, until: (t) => `Until ${t}`,
  log: 'Log', more: (n) => `Show ${n} more`, less: 'Show less', nothing: 'No work in this time',
  agents: 'Agents',
  undrawn: (names) => `Could not draw ${names || 'this screen'}.`,
  gone: 'This screen has ended. Run pelta show again in your terminal.',
};
