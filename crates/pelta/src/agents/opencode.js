// Written by `pelta init`, and taken out by `pelta init opencode --remove`.
// Hands what happens in OpenCode to Pelta, in the form other agents hand it to their hooks.
import { spawn, spawnSync } from 'node:child_process';

const PELTA = 'the path of pelta';
const PATIENCE = 3000;
const TOOLS = { bash: 'Bash', read: 'Read', edit: 'Edit', write: 'Write', apply_patch: 'apply_patch' };

function argumentsOf(args = {}) {
  return { command: args.command ?? args.patchText, file_path: args.filePath, content: args.content, new_string: args.newString };
}

export const Pelta = async ({ client, directory }) => {
  // An agent that another one started works for the same session.
  const parents = new Map(), models = new Map(), answers = new Map(), calls = new Map();
  const rootOf = (id) => (parents.has(id) ? rootOf(parents.get(id)) : id);
  const inputOf = (session, more) => JSON.stringify({ session_id: rootOf(session), cwd: directory, model: models.get(rootOf(session)), ...more });

  function hook(event, session, more) {
    try {
      const { stdout } = spawnSync(PELTA, ['hook', 'opencode', event], { input: inputOf(session, more), encoding: 'utf8', timeout: PATIENCE, windowsHide: true });
      const said = stdout ? JSON.parse(stdout) : {};
      if (said.systemMessage) client.tui.showToast({ body: { message: said.systemMessage, variant: 'info' } }).catch(() => {});
      return said.hookSpecificOutput?.additionalContext;
    } catch {}
  }
  function beside(event, session, more) {
    try {
      const child = spawn(PELTA, ['tend', 'opencode', event], { stdio: ['pipe', 'ignore', 'ignore'], detached: true, windowsHide: true });
      child.on('error', () => {});
      child.stdin.on('error', () => {});
      child.stdin.end(inputOf(session, more));
      child.unref();
    } catch {}
  }

  return {
    event: async ({ event: { type, properties } }) => {
      if (type === 'session.created') {
        const { id, parentID } = properties.info;
        if (parentID) parents.set(id, parentID);
        else beside('SessionStart', id);
      }
      const part = type === 'message.part.updated' && properties.part;
      if (part && part.type === 'text' && part.time?.end) answers.set(part.sessionID, part.text);
      if (type === 'session.idle' && !parents.has(properties.sessionID)) {
        const id = properties.sessionID, more = { last_assistant_message: answers.get(id) };
        hook('Stop', id, more);
        beside('Stop', id, more);
      }
    },
    'chat.message': async ({ sessionID }, { message, parts }) => {
      if (parents.has(sessionID)) return;
      models.set(sessionID, message.model?.modelID);
      const prompt = parts.filter((part) => part.type === 'text' && !part.synthetic).map((part) => part.text).join('\n');
      const said = hook('UserPromptSubmit', sessionID, { prompt });
      beside('UserPromptSubmit', sessionID, { prompt });
      if (said && parts.length) parts.push({ id: `${parts.at(-1).id}p`, sessionID, messageID: message.id, type: 'text', text: said, synthetic: true });
    },
    'tool.execute.before': async ({ tool, sessionID, callID }, { args }) => {
      if (!Object.hasOwn(TOOLS, tool)) return;
      const said = hook('PreToolUse', sessionID, { tool_name: TOOLS[tool], tool_input: argumentsOf(args) });
      calls.set(callID, { said, began: Date.now() });
    },
    // Only what a tool gives back reaches the agent, so it is told there what was said before too.
    'tool.execute.after': async ({ tool, sessionID, callID, args }, output) => {
      if (!Object.hasOwn(TOOLS, tool)) return;
      const { said, began } = calls.get(callID) || { began: Date.now() }, words = [said];
      calls.delete(callID);
      const more = { tool_name: TOOLS[tool], tool_input: argumentsOf(args), duration_ms: Date.now() - began };
      if (tool === 'bash') {
        more.tool_response = { stdout: output.output, exit_code: output.metadata?.exit };
        words.push(hook('PostToolUse', sessionID, more));
      }
      if (tool !== 'read') beside('PostToolUse', sessionID, more);
      const told = words.filter(Boolean).join('\n');
      if (told) output.output += `\n\n${told}`;
    },
    'shell.env': async ({ sessionID }, { env }) => {
      if (sessionID) env.OPENCODE_SESSION_ID = rootOf(sessionID);
    },
  };
};
