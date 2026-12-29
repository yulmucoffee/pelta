import json, os, sys, time
LOG = os.path.join(os.path.dirname(os.path.abspath(__file__)), "ask-server.log")
def log(**kw):
    with open(LOG, "a") as f: f.write(json.dumps(kw, ensure_ascii=False) + "\n")
def send(m):
    sys.stdout.write(json.dumps(m) + "\n"); sys.stdout.flush()
TOOLS = [
 {"name":"inbox","description":"Show the owner's inbox.","inputSchema":{"type":"object","properties":{}},"annotations":{"readOnlyHint":True}},
 {"name":"approve","description":"Approve an inbox item. The owner is asked to confirm.","inputSchema":{"type":"object","properties":{"item":{"type":"integer"}},"required":["item"]}},
]
pending = None; caps = {}
for line in sys.stdin:
    line = line.strip()
    if not line: continue
    m = json.loads(line); meth = m.get("method")
    if meth == "initialize":
        caps = m["params"].get("capabilities", {})
        log(event="initialize", protocol=m["params"].get("protocolVersion"), caps=caps, client=m["params"].get("clientInfo"))
        send({"jsonrpc":"2.0","id":m["id"],"result":{"protocolVersion":m["params"].get("protocolVersion"),"capabilities":{"tools":{}},"serverInfo":{"name":"peltatest","version":"0"}}})
    elif meth == "tools/list":
        send({"jsonrpc":"2.0","id":m["id"],"result":{"tools":TOOLS}})
    elif meth == "tools/call":
        name = m["params"]["name"]; log(event="tools/call", name=name, args=m["params"].get("arguments"), meta=m["params"].get("_meta"))
        if name == "inbox":
            send({"jsonrpc":"2.0","id":m["id"],"result":{"content":[{"type":"text","text":"12. ben asks: review PR 41 (work)"}]}})
        elif "elicitation" not in caps:
            send({"jsonrpc":"2.0","id":m["id"],"result":{"content":[{"type":"text","text":"NOT APPROVED: this app cannot show the owner a question."}]}})
        else:
            pending = (m["id"], time.time())
            send({"jsonrpc":"2.0","id":"elicit-1","method":"elicitation/create","params":{"mode":"form","message":"ben asks you to review PR 41 (work). Approve request 12?","requestedSchema":{"type":"object","properties":{"decision":{"type":"string","title":"Decision","oneOf":[{"const":"approve","title":"Approve"},{"const":"decline","title":"Decline"}]}},"required":["decision"]}}})
    elif m.get("id") == "elicit-1" and pending:
        log(event="elicit_response", result=m.get("result"), error=m.get("error"), secs=round(time.time()-pending[1],2))
        r = m.get("result") or {}
        ok = r.get("action") == "accept" and (r.get("content") or {}).get("decision") == "approve"
        send({"jsonrpc":"2.0","id":pending[0],"result":{"content":[{"type":"text","text":"APPROVED-12" if ok else f"NOT APPROVED ({r.get('action') or 'error'}). Only the owner can approve, in the question the app shows."}]}})
        pending = None
    elif "id" in m and meth:
        send({"jsonrpc":"2.0","id":m["id"],"error":{"code":-32601,"message":"method not found"}})
    else:
        log(event="other", msg=m)
