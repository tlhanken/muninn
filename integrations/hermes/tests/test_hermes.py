"""Runs the real `hermes` with the adapter, a real `muninn` and a stand-in for the model.

HERMES names the `hermes` program and MUNINN the `muninn` program.
"""

import json
import os
import shutil
import signal
import subprocess
import tempfile
import time
import unittest
from pathlib import Path

from model import Model

PLUGIN = Path(__file__).parent.parent / "muninn"
HERMES = os.environ.get("HERMES", "hermes")
MUNINN = os.environ.get("MUNINN", "muninn")


class HermesTest(unittest.TestCase):
    isolation = "in_process"

    def setUp(self):
        # Hermes puts sockets in here, whose names must be short.
        self.folder = Path(tempfile.mkdtemp(prefix="mh", dir="/tmp"))
        self.addCleanup(shutil.rmtree, self.folder, ignore_errors=True)
        self.hermes = self.folder / "h"
        shutil.copytree(PLUGIN, self.hermes / "plugins/muninn", ignore=shutil.ignore_patterns("__pycache__"))
        self.home = self.folder / "muninn"
        self.muninn("init")
        for name in ("p_robin", "a_hermes"):
            self.muninn("person", name, name)
        self.model = Model()
        self.addCleanup(self.model.close)
        self.addCleanup(self.stop)
        settings = {"command": MUNINN, "home": str(self.home), "owner": "p_robin", "clearance": "private"}
        (self.hermes / "muninn.json").write_text(json.dumps(settings))
        config = {
            "model": {"provider": "stand-in", "default": "stand-in", "context_length": 200000},
            "providers": {"stand-in": {"base_url": self.model.address, "key_env": "STAND_IN_KEY"}},
            "memory": {"provider": "muninn"},
            "plugins": {"isolation": self.isolation},
            "auxiliary": {"title_generation": {"enabled": False}},
            "curator": {"enabled": False},
            "model_catalog": {"enabled": False},
        }
        (self.hermes / "config.yaml").write_text(json.dumps(config))

    def stop(self):
        """Hermes leaves a gateway running for the next command."""
        for entry in Path("/proc").glob("[0-9]*"):
            try:
                variables = (entry / "environ").read_bytes().split(b"\0")
                if f"HERMES_HOME={self.hermes}".encode() in variables:
                    os.kill(int(entry.name), signal.SIGTERM)
            except (OSError, ProcessLookupError):
                continue
        time.sleep(1)

    def muninn(self, *args):
        command = [MUNINN, *args, "--home", str(self.home)]
        return subprocess.run(command, check=True, capture_output=True, text=True).stdout

    def say(self, text, *script, resume=None):
        """One turn of a conversation. Returns its requests to the model, as text, and its name."""
        self.model.requests.clear()
        self.model.script = list(script)
        environment = {
            "PATH": os.environ["PATH"],
            "HOME": str(self.folder),
            "HERMES_HOME": str(self.hermes),
            "STAND_IN_KEY": "made-up",
            "LANG": "C.UTF-8",
        }
        command = [HERMES, "chat", "--oneshot", "-q", text, *(["--resume", resume] if resume else [])]
        done = subprocess.run(
            command, env=environment, cwd=self.folder, capture_output=True, text=True, timeout=90, stdin=subprocess.DEVNULL
        )
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        name = next(line.split()[-1] for line in done.stdout.splitlines() if line.startswith("Session:"))
        return self.model.requests, name

    def saved(self, *words):
        """Waits until all of these words are in a transcript, and returns it."""
        for _ in range(100):
            for path in self.home.glob("spaces/*/episodes/**/transcript.md"):
                text = path.read_text()
                if all(word in text for word in words):
                    return text
            time.sleep(0.1)
        log = self.hermes / "logs/agent.log"
        self.fail(f"{words} were not saved\n" + "\n".join(line for line in log.read_text().splitlines() if "uninn" in line))

    def test_it_remembers_keeps_and_reminds(self):
        wish = "Always use metric."
        ask = "Remind me to water the kite when dinner comes up."
        self.say(
            f"My kite is red. {wish} {ask}",
            ("muninn_keep", {"text": wish}),
            ("muninn_remind", {"text": "water the kite", "because": ask, "about": ["dinner"]}),
            "Noted, a red kite",
        )
        answers = [message["content"] for message in self.model.requests[-1]["messages"] if message["role"] == "tool"]
        self.assertEqual(len(answers), 2, answers)
        for answer in answers:
            self.assertIn('"needs a person to confirm it": false', answer.replace("\\", ""))
        text = self.saved("My kite is red", "Noted, a red kite")
        self.assertEqual(text.count("My kite is red"), 1)
        self.assertIn("source:typed", text)

        # Another conversation starts with the fact and is offered the rest.
        requests, _ = self.say("What colour is my kite? I ask over dinner.", "Red")
        first = json.dumps(requests[0]["messages"])
        system = next(message["content"] for message in requests[0]["messages"] if message["role"] == "system")
        self.assertIn("Always use metric", str(system))
        asked = str(requests[0]["messages"][-1]["content"])
        self.assertIn("My kite is red", asked, first[-3000:])
        self.assertIn("water the kite", asked)


class HostedHermesTest(HermesTest):
    """The same, with plugins in a process of their own."""

    isolation = "host"


if __name__ == "__main__":
    unittest.main()
