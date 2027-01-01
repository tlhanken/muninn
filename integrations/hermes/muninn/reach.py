"""The two ways to Muninn: a program on this computer, or Gate."""

from __future__ import annotations

import json
import os
import select
import subprocess
import tempfile
import threading
import time
import urllib.error
import urllib.request
from typing import Any


class Unreachable(Exception):
    """Muninn did not answer, or asked to try again later."""


class Refused(Exception):
    """Muninn answered that the request itself is wrong."""


class Hook:
    """`muninn hook`, started when it is first needed and kept running.

    Search by meaning loads a model, which takes too long to do for each question.
    One process answers every conversation that uses the same home.
    """

    _shared: dict[tuple[str, str], "Hook"] = {}
    _shared_lock = threading.Lock()

    def __init__(self, command: str, home: str) -> None:
        self._command = [command, "hook", "--home", home]
        self._lock = threading.Lock()
        self._process: subprocess.Popen[bytes] | None = None
        self._problems: Any = None
        self._users = 0

    @classmethod
    def share(cls, command: str, home: str) -> "Hook":
        with cls._shared_lock:
            hook = cls._shared.setdefault((command, home), cls(command, home))
            hook._users += 1
            return hook

    def leave(self) -> None:
        """The last one to leave ends the process."""
        with self._shared_lock:
            self._users -= 1
            if self._users:
                return
            self._shared.pop((self._command[0], self._command[3]), None)
        # Whoever is still waiting for an answer may have it first.
        if self._lock.acquire(timeout=5):
            try:
                self._stop()
            finally:
                self._lock.release()

    def ask(self, request: dict[str, Any], timeout: float) -> dict[str, Any]:
        until = time.monotonic() + timeout
        if not self._lock.acquire(timeout=timeout):
            raise Unreachable("it is still busy with something else")
        try:
            try:
                answer = json.loads(self._exchange(json.dumps(request).encode() + b"\n", until))
            except (OSError, ValueError, Unreachable) as error:
                # Its next answer could belong to this request.
                reason = self._stop()
                raise Unreachable(reason or str(error)) from error
        finally:
            self._lock.release()
        if answer.get("ok"):
            return answer
        problem = answer.get("error", {})
        kind = Unreachable if problem.get("retry", True) else Refused
        raise kind(problem.get("message", "no reason given"))

    def _exchange(self, line: bytes, until: float) -> bytes:
        if self._process is None or self._process.poll() is not None:
            self._stop()
            self._start()
        into, out = self._process.stdin.fileno(), self._process.stdout.fileno()
        answer = b""
        while not answer.endswith(b"\n"):
            left = until - time.monotonic()
            ready = select.select([out], [into] if line else [], [], max(left, 0))
            if left <= 0 or not any(ready):
                raise Unreachable("it did not answer in time")
            if ready[1]:
                line = line[os.write(into, line) :]
            if ready[0]:
                part = os.read(out, 1 << 16)
                if not part:
                    raise Unreachable("it stopped")
                answer += part
        return answer

    def _start(self) -> None:
        self._problems = tempfile.TemporaryFile()
        self._process = subprocess.Popen(
            self._command,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=self._problems,
            bufsize=0,
            # Ctrl-C in the terminal is meant for Hermes.
            start_new_session=True,
        )
        os.set_blocking(self._process.stdin.fileno(), False)

    def _stop(self) -> str:
        """Ends the process and returns what it complained about, if it ended by itself."""
        process, self._process = self._process, None
        if process is None:
            return ""
        process.stdin.close()
        try:
            process.wait(timeout=1)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()
        process.stdout.close()
        with self._problems as problems:
            problems.seek(0)
            said = problems.read(2000).decode(errors="replace").strip()
        return said if process.returncode > 0 else ""


class Direct:
    """Muninn on this computer. It believes Hermes about who typed something."""

    def __init__(self, command: str, home: str, agent: str, clearance: str) -> None:
        self._hook = Hook.share(command, home)
        self._agent = agent
        self._clearance = clearance

    def call(
        self, tool: str, arguments: dict[str, Any], *, session: str, people: list[str], timeout: float
    ) -> dict[str, Any]:
        request = {
            "op": "call",
            "session": session,
            "people": people,
            "agent": self._agent,
            "clearance": self._clearance,
            "tool": tool,
            "arguments": arguments,
        }
        return self._hook.ask(request, timeout)["result"]

    def end(self, *, session: str, people: list[str], timeout: float) -> None:
        self._hook.ask({"op": "end", "session": session, "people": people}, timeout)

    def close(self) -> None:
        self._hook.leave()


class Gate:
    """Muninn behind Gate, for a Hermes in a sandbox of Gladsheim.

    Gate says which run this is, who is present and what the model may read.
    """

    def __init__(self, address: str, key: str) -> None:
        self._address = address
        self._headers = {"Authorization": f"Bearer {key}", "Content-Type": "application/json"}
        # Gate is on this side of any proxy.
        self._opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))

    def call(self, tool: str, arguments: dict[str, Any], *, timeout: float, **_: Any) -> dict[str, Any]:
        body = {
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {"name": tool, "arguments": arguments},
        }
        request = urllib.request.Request(self._address, json.dumps(body).encode(), self._headers)
        try:
            with self._opener.open(request, timeout=timeout) as response:
                answer = json.load(response)
            if "error" in answer:
                raise Refused(answer["error"]["message"])
            result = answer["result"]
            text = result["content"][0]["text"]
            if not result.get("isError"):
                return json.loads(text)
        except urllib.error.HTTPError as error:
            with error:
                said = error.read(500).decode(errors="replace")
            raise Unreachable(f"Gate answered {error.code}: {said}") from error
        except (OSError, ValueError, LookupError, TypeError) as error:
            raise Unreachable(str(error)) from error
        raise (Unreachable if result.get("_meta", {}).get("muninn/retry") else Refused)(text)

    def end(self, **_: Any) -> None:
        """Muninn closes the conversation by itself once the run has been quiet for a while."""

    def close(self) -> None:
        pass
