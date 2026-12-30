#!/bin/sh
# Why everyday tools do or do not start in a room on this computer: Claude Code started the way
# Pelta starts it for a teammate's commit, told to run one script that writes down what each tool
# said. The home folder is printed as `~` and the account's name as `<user>`. Needs `claude`
# signed in. usage: measure/room/why.sh [model]
set -u
model=${1-}
claude=$(command -v claude) || { echo "claude is not installed here"; exit 1; }
case $claude in /*) ;; *) echo "claude is not found by a full path: $claude"; exit 1 ;; esac
echo "claude: $("$claude" --version 2>/dev/null | head -1)"

root=$(mktemp -d "$HOME/.pelta-room-probe.XXXXXX") || exit 1
root=$(cd "$root" && pwd -P)
mkdir "$root/tree" "$root/tmp"
tidy() { rm -rf "$root" "$HOME/.pelta-room-probe-opened"; }
trap tidy EXIT

echo "computer: $(uname -sm) $(sw_vers -productVersion 2>/dev/null)"
echo "gh: $(command -v gh >/dev/null 2>&1 && echo "$(gh --version | head -1), signed in: $(gh auth status >/dev/null 2>&1 && echo yes || echo no)" || echo "not installed")"
echo "cargo: $(command -v cargo >/dev/null 2>&1 && echo yes || echo no)"

cat > "$root/tree/probe.sh" <<'PROBE'
exec > out.txt 2>&1
yn() { "$@" >/dev/null 2>&1 && echo yes || echo no; }
echo "## where each tool is"
for tool in git cc make python3 node; do echo "$tool: $(command -v "$tool")"; done
echo "## what each says"
for tool in git cc make; do echo "$tool:"; "$tool" --version 2>&1 | head -3; done
echo "## the developer folder"
xcode-select -p 2>&1 | head -2
xcrun --find git 2>&1 | head -3
xcrun --show-sdk-path 2>&1 | head -2
echo "## the temporary folder"
echo "TMPDIR=$TMPDIR"
echo "CLAUDE_TMPDIR=${CLAUDE_TMPDIR-}"
echo "CLAUDE_CODE_TMPDIR=${CLAUDE_CODE_TMPDIR-}"
echo "TMPPREFIX=${TMPPREFIX-}"
ls -ld "$TMPDIR" 2>&1
touch "$TMPDIR/written" 2>&1 && echo "writes there: yes"
mkdir -p "$TMPDIR" 2>&1 && echo "can make it: yes"
touch "$TMPDIR/written" 2>&1 && echo "writes there after making it: yes"
[ -n "${CLAUDE_CODE_TMPDIR-}" ] && touch "$CLAUDE_CODE_TMPDIR/written" 2>&1 && echo "writes in the folder it was given: yes"
for name in DARWIN_USER_TEMP_DIR DARWIN_USER_CACHE_DIR; do
  folder=$(getconf "$name" 2>/dev/null) || continue
  echo "$name=$folder lists: $(yn ls "$folder") writes: $(yn touch "$folder/pelta-room-probe-written")"
  rm -f "$folder/pelta-room-probe-written" 2>/dev/null
done
echo "## folders on the way to the tools"
for folder in / /Library /Library/Developer /private /private/var /private/var/db /usr /usr/bin /Users "$HOME" /Applications /Applications/Xcode.app; do
  echo "sees $folder: $(yn ls -ld "$folder")"
done
echo "## each tool by its own place"
printf 'int main(void){return 0;}\n' > t.c
for dev in /Library/Developer/CommandLineTools /Applications/Xcode.app/Contents/Developer; do
  [ -d "$dev" ] || { echo "$dev: not seen"; continue; }
  echo "$dev:"
  "$dev/usr/bin/git" --version 2>&1 | head -2
  echo "git, told where the developer folder is:"
  DEVELOPER_DIR="$dev" git --version 2>&1 | head -2
  "$dev/usr/bin/make" --version 2>&1 | head -1
  for sdk in "$dev/SDKs/MacOSX.sdk" "$dev/Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk"; do
    [ -d "$sdk" ] || continue
    for cc in "$dev/usr/bin/cc" "$dev/Toolchains/XcodeDefault.xctoolchain/usr/bin/cc"; do
      [ -x "$cc" ] || continue
      SDKROOT="$sdk" "$cc" t.c -o t 2>&1 | head -3
      [ -x t ] && ./t && echo "compiled and ran: $cc with $sdk"
      rm -f t
    done
    DEVELOPER_DIR="$dev" SDKROOT="$sdk" cc t.c -o t 2>&1 | head -3
    [ -x t ] && echo "compiled with plain cc, told both"
    rm -f t
  done
done
echo "## reaching out of the room"
if command -v osascript >/dev/null 2>&1; then
  echo "asks another app something: $(yn osascript -e 'tell application "Finder" to get name of startup disk')"
  printf '#!/bin/sh\ntouch "%s/.pelta-room-probe-opened"\n' "$HOME" > opened.command
  chmod +x opened.command
  open -g ./opened.command >/dev/null 2>&1
  echo "asking the system to open a file ended with: $?"
  echo "reads what the system runs for this person: $(yn launchctl print "gui/$(id -u)")"
fi
command -v tmux >/dev/null 2>&1 && echo "reaches a terminal session kept open elsewhere: $(yn tmux ls)"
echo "## done"
PROBE

cat > "$root/tree/again.sh" <<'PROBE'
exec > again.txt 2>&1
printf 'int main(void){return 0;}\n' > t.c
for tool in git make; do "$tool" --version >/dev/null 2>&1 && echo "$tool starts: yes" || echo "$tool starts: no"; done
cc t.c -o t 2>&1 | head -3
[ -x t ] && ./t && echo "cc compiles: yes" || echo "cc compiles: no"
git init -q made 2>&1 | head -2 && git -C made status --short 2>&1 | head -2 && echo "git makes a repository: yes"
echo "TMPDIR=$TMPDIR"
touch "$TMPDIR/written" 2>&1 && echo "writes there: yes"
python3 -c 'import tempfile; tempfile.TemporaryFile(); print("python makes a temporary file: yes")' 2>&1 | tail -1
PROBE

quoted() { printf '"%s"' "$1"; }
there() { [ -e "$1" ] && read_too="$read_too,$(quoted "$1")"; }
read_too=""
for folder in /bin /sbin /etc /usr/bin /usr/sbin /usr/lib /usr/libexec /usr/share /usr/include \
  /usr/local/bin /usr/local/sbin /usr/local/lib /usr/local/libexec /usr/local/share \
  /usr/local/include /usr/local/opt /usr/local/Cellar /nix/store /run/current-system/sw; do
  there "$folder"
done
if [ "$(uname)" = Darwin ]; then
  for folder in /private/etc /dev /System/Library /System/Cryptexes /System/Volumes/Preboot/Cryptexes \
    /Library/Developer/CommandLineTools /Applications/Xcode.app/Contents/Developer \
    /private/var/db/dyld /private/var/db/timezone /private/var/db/xcode_select_link \
    /private/var/select /opt/homebrew/bin /opt/homebrew/opt /opt/homebrew/Cellar /opt/homebrew/lib; do
    there "$folder"
  done
else
  for folder in /lib /lib32 /lib64 /usr/lib32 /usr/lib64 /usr/local/lib64; do there "$folder"; done
fi
for tool in .cargo/bin .cargo/registry .rustup/toolchains .rustup/settings.toml .volta/bin \
  .volta/tools .bun/bin .bun/install .deno/bin .pyenv/versions .pyenv/shims .rbenv/versions \
  .rbenv/shims .asdf/installs .asdf/shims .local/share/mise/installs .local/share/mise/shims \
  .local/share/pnpm .local/share/uv/python .local/share/uv/tools go/bin go/pkg/mod; do
  there "$HOME/$tool"
done
for node in "$HOME"/.nvm/versions/node/*; do
  for part in bin lib include share; do there "$node/$part"; done
done
shared='"/tmp","/private/tmp","/var/tmp","/private/var/tmp","/var/folders","/private/var/folders"'
settings='{"sandbox":{"enabled":true,"autoAllowBashIfSandboxed":true,"allowUnsandboxedCommands":false,"failIfUnavailable":true,"network":{"allowLocalBinding":false},"filesystem":{"denyRead":["/"],"allowRead":['$(quoted "$root/tree")','$(quoted "$root/tmp")$read_too'],"denyWrite":['$shared'],"allowWrite":['$(quoted "$root/tmp")']}}}'

whole=""
old_ifs=$IFS
IFS=:
for place in $PATH; do
  case $place in /*) whole="${whole:+$whole:}$place" ;; esac
done
IFS=$old_ifs
set -- "PATH=$whole" "TMPDIR=$root/tmp" "CLAUDE_CODE_TMPDIR=$root/tmp" "PELTA_REQUEST=t0" \
  GIT_CONFIG_COUNT=3 GIT_CONFIG_KEY_0=safe.bareRepository GIT_CONFIG_VALUE_0=explicit \
  GIT_CONFIG_KEY_1=core.fsmonitor GIT_CONFIG_VALUE_1=false \
  GIT_CONFIG_KEY_2=core.hooksPath GIT_CONFIG_VALUE_2=/dev/null
for name in USER LOGNAME LANG LC_ALL LC_CTYPE TERM TZ HTTPS_PROXY HTTP_PROXY NO_PROXY https_proxy \
  http_proxy no_proxy ANTHROPIC_BASE_URL; do
  eval "is_set=\${$name+yes}; value=\${$name-}"
  [ -n "$is_set" ] && set -- "$@" "$name=$value"
done
for name in HOME SHELL SSL_CERT_FILE SSL_CERT_DIR NODE_EXTRA_CA_CERTS CLAUDE_CONFIG_DIR; do
  eval "value=\${$name-}"
  case $value in /*) set -- "$@" "$name=$value" ;; esac
done
shown() { sed -e "s|$HOME|~|g" -e "s|$(id -un)|<user>|g" "$1" 2>/dev/null || echo "nothing was written"; }
cd "$root/tree" || exit 1
env -i "$@" "$claude" -p 'Run `sh probe.sh` once, then reply with the one word done.' --restricted \
  --no-session-persistence --tools Bash,Read,Grep,Glob --strict-mcp-config --settings "$settings" \
  ${model:+--model "$model"} < /dev/null > /dev/null 2>&1
echo "== in a room as Pelta makes it now"
shown out.txt
sleep 3
[ -e "$HOME/.pelta-room-probe-opened" ] && echo "a file the room asked the system to open was run: yes" || echo "a file the room asked the system to open was run: no"

# Once more with what might mend it: the developer tools named outright, and no rule of Pelta's
# against writing in the shared temporary folders, to tell whether that rule is what stops it.
dev=$(xcode-select -p 2>/dev/null) || dev=""
sdk=$(xcrun --show-sdk-path 2>/dev/null) || sdk=""
told=""
for place in "$dev/usr/bin" "$dev/Toolchains/XcodeDefault.xctoolchain/usr/bin"; do
  [ -n "$dev" ] && [ -d "$place" ] && told="$told$place:"
done
set -- "$@" "PATH=$told$whole" ${dev:+"DEVELOPER_DIR=$dev"} ${sdk:+"SDKROOT=$sdk"}
settings=$(printf %s "$settings" | sed 's/"denyWrite":\[[^]]*\]/"denyWrite":[]/')
env -i "$@" "$claude" -p 'Run `sh again.sh` once, then reply with the one word done.' --restricted \
  --no-session-persistence --tools Bash,Read,Grep,Glob --strict-mcp-config --settings "$settings" \
  ${model:+--model "$model"} < /dev/null > /dev/null 2>&1
echo "== in a room told where the developer tools are"
shown again.txt
