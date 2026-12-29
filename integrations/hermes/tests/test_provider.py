"""Runs the adapter against a real `muninn`, named by the MUNINN variable."""

import importlib.util
import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

SOURCE = Path(__file__).parent.parent / "muninn" / "__init__.py"
SPEC = importlib.util.spec_from_file_location("muninn_hermes", SOURCE)
adapter = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(adapter)

MUNINN = os.environ.get("MUNINN", "muninn")


class ProviderTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.hermes = Path(folder.name) / "hermes"
        self.hermes.mkdir()
        self.home = Path(folder.name) / "home"
        self.muninn("init")
        for name in ("p_robin", "p_sam", "a_hermes"):
            self.muninn("person", name, name)
        self.settings()

    def settings(self, **changes):
        settings = {
            "command": MUNINN,
            "home": str(self.home),
            "agent": "a_hermes",
            "owner": "p_robin",
            "clearance": "private",
            "people": {"1": "p_robin", "2": "p_sam"},
            "chats": {"-9": ["p_robin", "p_sam"]},
        }
        (self.hermes / "muninn.json").write_text(json.dumps({**settings, **changes}))

    def muninn(self, *args):
        command = [MUNINN, *args, "--home", str(self.home)]
        return subprocess.run(command, check=True, capture_output=True, text=True).stdout

    def provider(self, session, **kwargs):
        provider = adapter.MuninnProvider()
        provider.initialize(session, hermes_home=str(self.hermes), **kwargs)
        return provider

    def waiting(self):
        return len(list((self.hermes / "muninn-queue").glob("*.json")))

    def test_a_turn_is_saved_and_offered_later(self):
        first = self.provider("one")
        first.sync_turn("The kite is red", "Noted, a red kite")
        first.on_session_end([])
        first.flush()
        self.assertEqual(self.waiting(), 0)
        offered = self.provider("two").prefetch("What colour is the kite?")
        self.assertIn("> The kite is red", offered)
        # The agent's own words are found only when it searches.
        self.assertNotIn("Noted", offered)
        found = self.provider("two").handle_tool_call("muninn_search", {"query": "kite"})
        self.assertEqual(len(json.loads(found)["entries"]), 2)

    def test_known_facts_are_offered_with_their_source(self):
        first = self.provider("one")
        first.sync_turn("I like the red kite", "ok")
        first.on_session_end([])
        first.flush()
        episode = next(self.home.glob("spaces/*/episodes/**/transcript.md"))
        entry = next(li for li in episode.read_text().splitlines() if li.startswith("id: "))[4:] + "#m_1"
        page = episode
        while page.parent.name != "spaces":
            page = page.parent
        page = page / "pages" / "robin.md"
        page.parent.mkdir()
        labels = f"learned:2026-01-02 by:p_robin via:stated conf:high level:private trust:yes ev:{entry}"
        page.write_text(
            "---\nid: p_robin\nformat: 1\ntype: person\ntitle: Robin\n---\n\n## Facts\n\n"
            f"- [f_1] favourite toy is a kite {{{labels}}}\n"
        )
        offered = self.provider("two").prefetch("hello there")
        self.assertIn("- Robin: favourite toy is a kite (high, f_1)", offered)
        found = json.loads(self.provider("two").handle_tool_call("muninn_search", {"query": "toy"}))
        self.assertEqual(found["facts"][0]["from"], [entry])
        self.assertEqual(found["entries"][0]["text"], "I like the red kite")

    def test_an_outage_does_not_stop_hermes_or_lose_a_turn(self):
        self.settings(command="/nowhere/muninn")
        provider = self.provider("one")
        provider.sync_turn("first words", "reply")
        provider.sync_turn("second words", "reply")
        self.assertEqual(provider.prefetch("words"), "")
        provider.flush()
        self.assertEqual(self.waiting(), 2)
        # Muninn is back, and Hermes has been restarted.
        self.settings()
        self.provider("two").flush()
        self.assertEqual(self.waiting(), 0)
        path = next(self.home.glob("spaces/*/episodes/**/transcript.md"))
        text = path.read_text()
        self.assertLess(text.index("first words"), text.index("second words"))

    def test_a_turn_sent_twice_is_kept_once(self):
        provider = self.provider("one")
        with provider._send_lock:
            provider.sync_turn("only once", "reply")
            path = next((self.hermes / "muninn-queue").glob("*.json"))
            copy = path.read_text()
        provider.flush()
        path.write_text(copy)  # Hermes stopped before it could remove the file.
        provider.flush()
        path = next(self.home.glob("spaces/*/episodes/**/transcript.md"))
        self.assertEqual(path.read_text().count("only once"), 1)

    def test_each_chat_reaches_only_its_own_people(self):
        direct = self.provider("dm", user_id="1", chat_id="1")
        direct.sync_turn("Sam gets a kite", "ok")
        direct.flush()
        group = self.provider("group", user_id="1", chat_id="-9")
        self.assertEqual(group.prefetch("kite"), "")
        group.on_turn_start(1, "hi", author_id="2")
        group.sync_turn("dinner at six", "ok")
        group.flush()
        spaces = sorted(path.name for path in (self.home / "spaces").iterdir())
        self.assertEqual(spaces, ["a_hermes+p_robin", "a_hermes+p_robin+p_sam"])
        self.assertIn(" p_sam {", next(self.home.glob("spaces/*p_sam/episodes/**/*.md")).read_text())

    def test_strangers_and_unknown_chats_are_left_out(self):
        for who in (
            {"user_id": "7", "chat_id": "7"},
            {"user_id": "1", "chat_id": "-5"},
            {"agent_context": "cron"},
        ):
            provider = self.provider("x", **who)
            provider.sync_turn("hello", "hi")
            self.assertEqual(provider.prefetch("hello"), "")
        group = self.provider("group", user_id="1", chat_id="-9")
        group.on_turn_start(1, "hi", author_id="7")
        group.sync_turn("hello", "hi")
        self.assertEqual(self.waiting(), 0)
        self.assertEqual(list((self.home / "spaces").iterdir()), [])

    def test_refused_turns_are_kept_aside(self):
        self.settings(people={"3": "p_unknown"})
        provider = self.provider("x", user_id="3", chat_id="3")
        provider.sync_turn("precious words", "ok")
        provider.flush()
        refused = next((self.hermes / "muninn-queue").glob("*.refused"))
        self.assertIn("precious words", refused.read_text())


if __name__ == "__main__":
    unittest.main()
