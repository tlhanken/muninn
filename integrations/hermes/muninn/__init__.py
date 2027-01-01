"""Connects Hermes to Muninn v2.

Every turn is first written to a queue on disk and then handed to Muninn. When
Muninn cannot be reached, the conversation goes on and the queue waits.

The settings are in `muninn.json` in the Hermes home; see README.md.
"""

from __future__ import annotations

import json
import logging
import os
import re
import shutil
import threading
import time
import uuid
from collections import deque
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, NamedTuple

from hermes_sdk import Plugin
from hermes_sdk.memory import MemoryProvider, RecallStatus, spawn_context_thread

from . import tools, words
from .reach import Direct, Gate, Refused, Unreachable

logger = logging.getLogger(__name__)

SETTINGS = "muninn.json"
# Written by nix/hermes.nix. Otherwise there is none.
DEFAULTS = Path(__file__).parent / "defaults.json"
LEVELS = ["open", "private", "keep-local"]
# Where whoever types is the owner of this computer. A web hook has no user either, but is nobody.
OWN_PLATFORMS = {"cli", "tui", "gui", "desktop", "acp", "local"}
# Hermes puts files, quotes and notes into the message itself, each below such a line.
ADDED = ("[", "--- ")
# Hermes waits 8 seconds for what is offered, and no longer.
RECALL_SECONDS = 6
SAVE_SECONDS = 20
GOODBYE_SECONDS = 4


class Author(NamedTuple):
    """Who wrote a turn, as Hermes says it."""

    id: str | None = None
    name: str | None = None
    is_bot: bool = False


class MuninnProvider(MemoryProvider):
    def __init__(self) -> None:
        self._settings: dict[str, Any] = {}
        self._reach: Direct | Gate | None = None
        self._folder = Path()
        self._session = ""
        self._platform = ""
        self._chat: str | None = None
        self._is_direct = True
        self._user: str | None = None
        self._author = Author()
        self._project: str | None = None
        self._store: Any = None
        self._problem = ""
        self._standing: list[str] = []
        self._offered = 0
        self._earlier: deque[str] = deque(maxlen=3)
        # What was asked and may not be saved yet, with its key and time.
        self._asked: dict[str, tuple[str, str]] = {}
        self._send_lock = threading.Lock()

    # Hermes calls these.

    @property
    def name(self) -> str:
        return "muninn"

    def is_available(self) -> bool:
        return True

    def get_config_schema(self) -> list[dict[str, Any]]:
        return [
            {"key": "command", "description": "The muninn program", "default": "muninn"},
            {"key": "home", "description": "Muninn's home folder", "required": True},
            {"key": "agent", "description": "This agent's ID", "default": "a_hermes"},
            {"key": "owner", "description": "Your ID, such as p_robin", "required": True},
            {
                "key": "clearance",
                "description": "What the model may read. keep-local is only for one on your own computer",
                "default": "private",
                "choices": LEVELS,
            },
        ]

    def save_config(self, values: dict[str, Any], hermes_home: str) -> None:
        path = Path(hermes_home) / SETTINGS
        new = path.with_suffix(".new")
        new.write_text(json.dumps({**_read_settings(path), **values}, indent=2) + "\n", encoding="utf-8")
        new.replace(path)

    def bind_store(self, store: Any) -> None:
        self._store = store

    def initialize(self, session_id: str, **kwargs: Any) -> None:
        home = Path(kwargs["hermes_home"])
        self._folder = home / "muninn-queue"
        self._session = session_id
        self._platform = str(kwargs.get("platform") or "")
        self._chat = _text(kwargs.get("chat_id"))
        self._user = _text(kwargs.get("user_id"))
        self._is_direct = kwargs.get("chat_type") == "dm" or self._chat in (None, self._user)
        folder = _text(kwargs.get("cwd"))
        if folder and Path(folder) != Path.home():
            self._project = Path(folder).name
        # Scheduled jobs and helpers do not speak for a person.
        if kwargs.get("agent_context", "primary") != "primary":
            return
        try:
            self._settings = {**_read_settings(DEFAULTS), **_read_settings(home / SETTINGS)}
            self._reach = self._find()
        except ValueError as error:
            logger.warning("Muninn is off: %s", error)
            self._problem = str(error)
            return
        spawn_context_thread(self.flush, name="muninn-flush").start()

    def on_turn_start(
        self, turn_number: int, message: Any, author_id: Any = None, author_name: Any = None, author_is_bot: bool = False, **kwargs: Any
    ) -> None:
        self._author = Author(_text(author_id), _text(author_name), bool(author_is_bot))
        self._offered = 0

    def system_prompt_block(self) -> str:
        if self._problem:
            # Hermes shows no warning from here in every program it has.
            return f"The memory Muninn is off. Tell the person once, with the reason: {self._problem}"
        # Nobody has written yet. Whoever opened the conversation is in the chat.
        people = self._people(self._author if self._author.id else Author(self._user))
        if people is None:
            return ""
        try:
            facts = self._call("standing_facts", {}, people)["facts"]
        except (Unreachable, Refused) as error:
            logger.warning("Muninn could not say what every conversation starts with: %s", error)
            facts = []
        self._standing = [fact["id"] for fact in facts]
        return words.standing(facts)

    def prefetch(self, query: str, *, session_id: str = "") -> str:
        self._offered = 0
        people = self._people(self._author)
        if people is None or not query.strip():
            return ""
        self._asked.pop(query, None)
        self._asked[query] = (uuid.uuid4().hex, _now())
        arguments = {"question": query, "earlier": list(self._earlier), "seen": self._standing}
        self._earlier.append(query)
        if self._project:
            arguments["project"] = self._project
        try:
            found = self._call("recall", arguments, people, session_id)
        except (Unreachable, Refused) as error:
            logger.warning("Muninn could not recall: %s", error)
            return ""
        text, self._offered = words.offered(found)
        return text

    def recall_status(self) -> RecallStatus | None:
        return RecallStatus("Muninn", self._offered) if self._offered else None

    def sync_turn(
        self,
        user_content: str,
        assistant_content: str,
        *,
        session_id: str = "",
        messages: list[dict[str, Any]] | None = None,
        turn_author: dict[str, Any] | None = None,
    ) -> None:
        # Not the one from `on_turn_start`, because somebody else may have begun the next turn.
        given = turn_author or {}
        author = Author(_text(given.get("id")), _text(given.get("name")), bool(given.get("is_bot")))
        people = self._people(author)
        if people is None:
            return
        # What a tool call saved already has the same key, and is passed over.
        asked = self._asked.pop(user_content, None) or (uuid.uuid4().hex, _now())
        turn = [
            self._question(user_content, asked, _began(user_content, messages), author),
            {"key": uuid.uuid4().hex, "by": "agent", "text": assistant_content, "at": _now()},
        ]
        self._save([message for message in turn if message["text"].strip()], people, session_id)
        self.flush()

    def on_session_end(self, messages: Any = None) -> None:
        self._end()
        self.flush(GOODBYE_SECONDS)

    def on_session_switch(self, new_session_id: str, *, reset: bool = False, **kwargs: Any) -> None:
        if new_session_id == self._session:
            return
        if not reset:  # Otherwise the end came before this.
            self._end()
        self._session = new_session_id
        self._asked.clear()
        self._earlier.clear()

    def get_tool_schemas(self) -> list[dict[str, Any]]:
        return tools.SCHEMAS

    def handle_tool_call(self, tool_name: str, args: dict[str, Any], **kwargs: Any) -> str:
        if tool_name not in tools.BEHIND:
            return _problem(f"there is no tool {tool_name}")
        people = self._people(self._author)
        if people is None:
            return _problem("Muninn is off for this chat")
        if tool_name in tools.QUOTING and not self._save_question(people):
            return _problem("Muninn could not save what was typed here, so nothing can be quoted from it")
        try:
            found = self._call(tools.BEHIND[tool_name], args, people)
        except Unreachable as error:
            logger.warning("Muninn is unreachable: %s", error)
            return _problem("memory cannot be reached right now")
        except Refused as error:
            return _problem(str(error))
        return json.dumps(found, ensure_ascii=False)

    def shutdown(self) -> None:
        if self._reach is not None:
            self.flush(GOODBYE_SECONDS)
            self._reach.close()
            self._reach = None

    # Who is here.

    def _people(self, author: Author) -> list[str] | None:
        """Everyone in the chat, or None when unsure.

        A wrong guess would show one person's memories to another, so an unknown
        chat or speaker is neither saved nor offered anything.
        """
        if self._reach is None or author.is_bot:
            return None
        if isinstance(self._reach, Gate):
            # Gate knows who is present, and it is nobody from a chat.
            return [] if self._platform in OWN_PLATFORMS else None
        speaker = self._speaker(author)
        people = self._settings.get("chats", {}).get(f"{self._platform}:{self._chat}", [])
        if self._platform in OWN_PLATFORMS or (self._is_direct and not people):
            people = [speaker]
        if speaker is None or speaker not in people:
            logger.warning("Muninn is off for this turn: %s does not list who is here", SETTINGS)
            return None
        return sorted({*people, self._settings["agent"]})

    def _speaker(self, author: Author) -> str | None:
        if self._platform in OWN_PLATFORMS:
            return self._settings.get("owner")
        # In a group, a turn that names nobody could be anybody's.
        account = author.id or (self._user if self._is_direct else None)
        return self._settings.get("people", {}).get(f"{self._platform}:{account}")

    # Saving.

    def _question(self, text: str, asked: tuple[str, str], is_typed: bool | None, author: Author) -> dict[str, Any]:
        """`is_typed` is None for what Hermes wrote itself."""
        if is_typed is None:
            return {"key": asked[0], "by": "tool", "text": text, "at": asked[1]}
        words = self._typed(text, author) if is_typed else None
        message = {"key": asked[0], "by": "person" if words else "pasted", "text": words or text, "at": asked[1]}
        person = self._speaker(author)
        if person and isinstance(self._reach, Direct):
            message["person"] = person
        return message

    def _typed(self, text: str, author: Author) -> str | None:
        """The words of the person, or None if words of others may be among them.

        Muninn tells typing from pasting by the length, and needs no help with that.
        """
        if self._platform in OWN_PLATFORMS:
            return None if any(line.startswith(ADDED) for line in text.splitlines()) else text
        # In a group, Hermes puts the name before the message.
        name = re.escape(" ".join("".join(c for c in author.name or "" if c not in "[]|").split()))
        words = re.sub(rf"\A\[{name}( \| Slack user <@\w+>)?\] ", "", text) if name else text
        # A chat app adds quotes, forwards and files in ways of its own, but always on lines of their own.
        return None if len(words.strip().splitlines()) != 1 or words.startswith(ADDED) else words

    def _save_question(self, people: list[str]) -> bool:
        """Saves what the person typed in this turn before the turn is over."""
        # The store leaves out what Hermes wrote in the name of the person.
        recent = self._store.recent(20) if self._store else []
        typed = [message.text for message in recent if message.role == "user"]
        if not self._asked or not typed or typed[-1] != next(reversed(self._asked)):
            return False
        text = typed[-1]
        self._save([self._question(text, self._asked[text], True, self._author)], people)
        return self.flush(RECALL_SECONDS)

    def _save(self, messages: list[dict[str, Any]], people: list[str], session: str = "") -> None:
        self._enqueue({"op": "save", "session": session or self._session, "people": people, "messages": messages})

    def _end(self) -> None:
        people = self._people(self._author)
        if people is not None:
            self._enqueue({"op": "end", "session": self._session, "people": people})

    def _enqueue(self, request: dict[str, Any]) -> None:
        # Another Hermes may use the same folder.
        path = self._folder / f"{time.time_ns():020}-{uuid.uuid4().hex[:8]}.json"
        new = path.with_suffix(".new")
        self._folder.mkdir(mode=0o700, parents=True, exist_ok=True)
        with open(os.open(new, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "w", encoding="utf-8") as file:
            json.dump(request, file, ensure_ascii=False)
            file.flush()
            os.fsync(file.fileno())
        new.rename(path)

    def flush(self, seconds: float = SAVE_SECONDS) -> bool:
        """Sends what is waiting, oldest first, and stops at the first failure."""
        until = time.monotonic() + seconds
        if not self._send_lock.acquire(timeout=seconds):
            return False
        try:
            for path in sorted(self._folder.glob("*.json")):
                try:
                    self._send(json.loads(path.read_text(encoding="utf-8")), until - time.monotonic())
                except FileNotFoundError:
                    continue  # Another Hermes has sent it.
                except Unreachable as error:
                    logger.warning("Muninn is unreachable, %s waits: %s", path.name, error)
                    return False
                except (Refused, ValueError, LookupError) as error:
                    # Trying again would not help. The words are kept for a person.
                    logger.error("Muninn refused %s: %s", path.name, error)
                    path.rename(path.with_suffix(".refused"))
                    continue
                path.unlink(missing_ok=True)
            return True
        finally:
            self._send_lock.release()

    def _send(self, request: dict[str, Any], timeout: float) -> None:
        reach = self._reach
        if reach is None or timeout <= 0:
            raise Unreachable("there was no time left")
        where = {"session": request["session"], "people": request["people"], "timeout": timeout}
        if request["op"] == "end":
            reach.end(**where)
        else:
            reach.call("save_messages", {"messages": request["messages"]}, **where)

    # Talking to Muninn.

    def _call(self, tool: str, arguments: dict[str, Any], people: list[str], session: str = "") -> dict[str, Any]:
        if self._reach is None:
            raise Unreachable("it has been shut down")
        session = session or self._session
        return self._reach.call(tool, arguments, session=session, people=people, timeout=RECALL_SECONDS)

    def _find(self) -> Direct | Gate:
        """The way to Muninn. Raises ValueError when the settings cannot work."""
        settings = self._settings
        if settings.get("gate"):
            key = os.environ.get(settings.get("gate_key", "GATE_KEY"))
            if not key:
                raise ValueError("there is no key for Gate in the environment")
            return Gate(settings["gate"], key)
        settings.setdefault("agent", "a_hermes")
        for key in ("people", "chats"):
            # The same number can be somebody else on another platform.
            bare = [name for name in settings.get(key, {}) if not re.fullmatch(r"[a-z0-9_-]+:.+", name)]
            if bare:
                raise ValueError(f"`{key}` in {SETTINGS} names {bare[0]} without its platform, such as telegram:{bare[0]}")
        missing = [name for name in ("home", "owner") if not settings.get(name)]
        if missing:
            raise ValueError(f"{SETTINGS} does not say {' or '.join(missing)}")
        command = shutil.which(os.path.expanduser(settings.get("command") or "muninn"))
        if command is None:
            raise ValueError("the program `muninn` was not found")
        home = os.path.expanduser(settings["home"])
        if not os.path.isdir(home):
            raise ValueError(f"there is no folder {home}. Make one with `muninn init --home {home}`")
        clearance = settings.get("clearance", "open")
        if clearance not in LEVELS:
            raise ValueError(f"`clearance` should be one of {', '.join(LEVELS)}")
        return Direct(command, home, settings["agent"], clearance)


def _began(text: str, messages: list[dict[str, Any]] | None) -> bool | None:
    """Whether a person began this turn. Hermes also begins some by itself, such as when a
    program in the background has finished, and marks those: None. False when unsure."""
    for message in reversed(messages or []):
        if message.get("role") == "user" and text in _flatten(message.get("content")):
            return None if message.get("display_kind") else True
    return False


def _flatten(content: Any) -> str:
    if isinstance(content, list):
        return "\n".join(str(part.get("text") or "") for part in content if isinstance(part, dict))
    return str(content or "")


def _problem(message: str) -> str:
    return json.dumps({"error": message}, ensure_ascii=False)


def _text(value: Any) -> str | None:
    return None if value in (None, "") else str(value)


def _now() -> str:
    return datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def _read_settings(path: Path) -> dict[str, Any]:
    if not path.is_file():
        return {}
    settings = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(settings, dict):
        raise ValueError(f"{path.name} should hold one JSON object")
    return settings


plugin = Plugin()
plugin.memory(MuninnProvider)
