"""A stand-in for a language model that says what it is told to."""

import json
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer


class Model:
    """`script` holds the answers in order: a text, or a tool and its arguments.
    After the last one it says "ok". `requests` is what Hermes sent."""

    def __init__(self, *script):
        self.script = list(script)
        self.requests = []
        model = self

        class Handler(BaseHTTPRequestHandler):
            protocol_version = "HTTP/1.1"

            def log_message(self, *args):
                pass

            def do_GET(self):
                self.reply("application/json", {"object": "list", "data": [{"id": "stand-in", "context_length": 200000}]})

            def do_POST(self):
                body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
                if not self.path.endswith("/chat/completions"):
                    return self.reply("application/json", {})
                model.requests.append(body)
                message = model.next()
                finish = "tool_calls" if "tool_calls" in message else "stop"
                answer = {"id": "x", "created": 1, "model": "stand-in", "usage": {"prompt_tokens": 1, "completion_tokens": 1, "total_tokens": 2}}
                if body.get("stream"):
                    choice = {"index": 0, "delta": message, "finish_reason": finish}
                    chunk = {**answer, "object": "chat.completion.chunk", "choices": [choice]}
                    return self.reply("text/event-stream", f"data: {json.dumps(chunk)}\n\ndata: [DONE]\n\n")
                choice = {"index": 0, "message": message, "finish_reason": finish}
                self.reply("application/json", {**answer, "object": "chat.completion", "choices": [choice]})

            def reply(self, kind, body):
                data = (body if isinstance(body, str) else json.dumps(body)).encode()
                self.send_response(200)
                self.send_header("Content-Type", kind)
                self.send_header("Content-Length", str(len(data)))
                self.end_headers()
                self.wfile.write(data)

        self.server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.address = f"http://127.0.0.1:{self.server.server_port}/v1"
        threading.Thread(target=self.server.serve_forever, daemon=True).start()

    def next(self):
        said = self.script.pop(0) if self.script else "ok"
        if isinstance(said, str):
            return {"role": "assistant", "content": said}
        name, arguments = said
        call = {"index": 0, "id": f"call_{len(self.requests)}", "type": "function"}
        call["function"] = {"name": name, "arguments": json.dumps(arguments)}
        return {"role": "assistant", "content": None, "tool_calls": [call]}

    def close(self):
        self.server.shutdown()
        self.server.server_close()
