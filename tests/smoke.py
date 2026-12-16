"""End-to-end checks against a private loopback model and a fresh Rust process."""
import argparse
import base64
from contextlib import contextmanager
import http.client
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from io import BytesIO
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import threading
import time
import wave


ROOT = Path(__file__).resolve().parents[1]
KEY = "deterministic-local-fixture-key"
LEVEL = "junior"


def fake_audio():
    """Create a tiny PCM clip without external encoders."""
    target = BytesIO()
    with wave.open(target, "wb") as clip:
        clip.setnchannels(1)
        clip.setsampwidth(2)
        clip.setframerate(24000)
        clip.writeframes(b"\0\0" * 240)
    return target.getvalue()


class Upstream(BaseHTTPRequestHandler):
    """A deterministic model stand-in that only listens on loopback."""

    cancel_observed = threading.Event()
    analysis_retry_calls = 0

    def log_message(self, *args):
        return

    def document(self, status, data):
        raw = json.dumps(data, ensure_ascii=False).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(raw)))
        self.end_headers()
        self.wfile.write(raw)

    def sse(self, data):
        self.wfile.write(b"data: " + json.dumps(data, ensure_ascii=False).encode() + b"\n\n")
        self.wfile.flush()

    def do_POST(self):
        data = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        anthropic = self.path == "/v1/messages"
        assert self.path in ("/v1/messages", "/v1/chat/completions")
        if "audio" in data:
            assert self.headers.get("api-key") == KEY
            assert data["audio"]["format"] == "wav"
            encoded = base64.b64encode(fake_audio()).decode()
            return self.document(200, {"choices": [{"message": {"audio": {"data": encoded}}}]})
        if anthropic:
            assert self.headers.get("x-api-key") == KEY
        else:
            assert self.headers.get("Authorization") == f"Bearer {KEY}"

        system = data.get("system") or data["messages"][0]["content"]
        user = data["messages"][-1]["content"]
        if "fixture upstream fail" in user:
            return self.document(400, {"error": {"message": "fixture rejection"}})
        elif "English-Chinese bilingual teacher" in system:
            assert "temperature" not in data
            reply = json.dumps({
                "translation": "User: 夹具翻译\nAI: 很好。",
                "grammarCorrections": [],
                "assistantReplyInsight": {"structure": "SVO", "grammar": "simple past", "whyThisReply": "Natural."},
                "keyWords": [],
                "suggestions": ["Try another example."],
            }, ensure_ascii=False)
            if "fixture analyze retry" in user:
                Upstream.analysis_retry_calls += 1
                if Upstream.analysis_retry_calls == 1:
                    reply = "first reply is deliberately not JSON"
        elif "only from SOURCE" in system:
            reply = "deliberately invalid course output"
        elif "cloze exercises" in system:
            reply = '{"cards":[]}'
        elif "<learner_answer>" in user:
            reply = '{"score":83,"feedback":"Well done","correction":"I like tea.","nextStep":"Try another."}'
        else:
            reply = "Fixture stream result."

        if not data["stream"]:
            return self.document(200, {"content": [{"type": "text", "text": reply}]})
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.end_headers()

        def delta(text):
            if anthropic:
                self.sse({"type": "content_block_delta", "delta": {"type": "text_delta", "text": text}})
            else:
                self.sse({"choices": [{"delta": {"content": text}, "finish_reason": None}]})

        if "fixture cancel" in user:
            try:
                for _ in range(100):
                    delta("fixture cancellation check ")
                    time.sleep(0.03)
            except (BrokenPipeError, ConnectionResetError):
                self.cancel_observed.set()
            return
        if "fixture partial" in user:
            delta("Partial fixture reply.")
            return

        try:
            split = len(reply) // 2
            delta(reply[:split])
            time.sleep(0.04)
            delta(reply[split:])
            if anthropic:
                self.sse({"type": "message_stop"})
            else:
                self.wfile.write(b"data: [DONE]\n\n")
                self.wfile.flush()
        except (BrokenPipeError, ConnectionResetError):
            return


def port():
    """Reserve an ephemeral port long enough to pick a fresh listener address."""
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


def request(p, route, body=None, extra_headers=None):
    """Do not follow redirects or use system proxies in test requests."""
    connection = http.client.HTTPConnection("127.0.0.1", p, timeout=12)
    try:
        headers = {"Content-Type": "application/json"}
        if extra_headers:
            headers.update(extra_headers)
        connection.request("GET" if body is None else "POST", route,
                           body=None if body is None else json.dumps(body).encode(),
                           headers=headers)
        response = connection.getresponse()
        return response.status, {key.lower(): val for key, val in response.getheaders()}, response.read()
    finally:
        connection.close()


def obj(p, route, body=None, status=200):
    got, _, response = request(p, route, body)
    assert got == status, (route, got, status, response[:160])
    return json.loads(response)


def events(p, route, body):
    status, headers, raw = request(p, route, body)
    assert status == 200 and headers["content-type"].startswith("text/event-stream"), (status, route)
    assert headers["x-accel-buffering"] == "no"
    return [json.loads(line[6:]) for line in raw.splitlines() if line.startswith(b"data: ")]


@contextmanager
def serve(binary, mock_port, kind, tts):
    """Start the self-contained binary in an empty working directory; never read .env files."""
    p = port()
    prefix = kind.upper()
    upstream = f"http://127.0.0.1:{mock_port}"
    with tempfile.TemporaryDirectory(prefix="lingolevel-test-") as tmp:
        cwd = Path(tmp)
        env = {
            "PATH": os.environ.get("PATH", "/usr/bin:/bin"),
            "BIND_HOST": "127.0.0.1", "PORT": str(p), "PROVIDER": kind,
            f"{prefix}_API_KEY": KEY, f"{prefix}_CHAT_MODEL": "fixture-chat",
            f"{prefix}_ANALYZE_MODEL": "fixture-analyze",
            f"{prefix}_BASE_URL": upstream + ("/v1" if kind == "openai" else ""),
            "REQUEST_TIMEOUT_MS": "6000",
            "TTS_PROVIDER": "mimo" if tts else "none",
            "MIMO_TTS_BASE_URL": upstream + "/v1", "MIMO_TTS_API_KEY": KEY,
        }
        with open(cwd / "server.log", "w+", encoding="utf-8") as log:
            proc = subprocess.Popen([str(binary)], cwd=cwd, env=env, stdout=log, stderr=log, text=True)
            try:
                deadline = time.monotonic() + 8
                while time.monotonic() < deadline and proc.poll() is None:
                    try:
                        if request(p, "/api/server-config")[0] == 200:
                            break
                    except OSError:
                        time.sleep(0.05)
                else:
                    log.seek(0)
                    raise AssertionError("Rust server did not start: " + log.read())
                yield p
            finally:
                if proc.poll() is None:
                    proc.terminate()
                    try:
                        proc.wait(timeout=8)
                    except subprocess.TimeoutExpired:
                        proc.kill()
                        proc.wait()


def chat_body(text="Hello fixture"):
    return {"level": LEVEL, "scenarioInfo": None, "messages": [{"role": "user", "content": text}]}


def checks(p, binary):
    """Exercise the eight browser endpoints and externally observable failure and security behavior."""
    version_out = subprocess.check_output([str(binary), "--version"], text=True).strip()
    assert version_out.startswith("lingolevel "), version_out
    subprocess.run([str(binary), "--healthcheck"], env={"PORT": str(p)}, check=True)
    h_status, h_headers, h_body = request(p, "/healthz")
    assert h_status == 200 and h_body == b"ok" and h_headers["cache-control"] == "no-store"

    config = obj(p, "/api/server-config")
    assert set(config) == {"version", "commit", "provider", "chatModel", "analyzeModel", "availableModels", "baseUrl",
                           "requestTimeoutMs", "maxOutputTokens", "maxContextMessages",
                           "fillBlankBatchSize", "fillBlankAttempts"}
    assert config["version"] and config["commit"]
    assert KEY not in json.dumps(config) and config["availableModels"] == ["fixture-chat", "fixture-analyze"]
    status, headers, html = request(p, "/")
    assert status == 200 and b"LingoLevel" in html
    assert "script-src 'self'" in headers["content-security-policy"] and "unsafe-inline" not in headers["content-security-policy"]
    assert headers["x-content-type-options"] == "nosniff"
    assert "microphone=(self)" in headers["permissions-policy"]
    svg_status, svg_headers, svg_body = request(p, "/favicon.svg")
    assert svg_status == 200 and b"<svg" in svg_body and "sandbox" in svg_headers["content-security-policy"]
    assert request(p, "/assets/does-not-exist.js")[0] == 404
    cross_status, _, cross_raw = request(p, "/api/chat", chat_body(), {"Origin": "https://evil.invalid"})
    assert cross_status == 403 and json.loads(cross_raw)["error"] == "CROSS_ORIGIN_FORBIDDEN"
    fetch_status, _, fetch_raw = request(p, "/api/chat", chat_body(), {"Sec-Fetch-Site": "cross-site"})
    assert fetch_status == 403 and json.loads(fetch_raw)["error"] == "CROSS_ORIGIN_FORBIDDEN"
    assert obj(p, "/api/missing", status=404)["error"] == "NOT_FOUND"
    assert obj(p, "/api/chat", {**chat_body(), "model": "outside-list"}, 400)["error"] == "MODEL_NOT_ALLOWED"
    assert obj(p, "/api/chat", {**chat_body(), "messages": [{"role": "system", "content": "not a dialogue turn"}]}, 400)["error"] == "INVALID_MESSAGES"
    assert obj(p, "/api/chat", {**chat_body(), "messages": []}, 400)["error"] == "INVALID_MESSAGES"

    chat = events(p, "/api/chat", chat_body())
    assert [v["type"] for v in chat] == ["delta", "delta", "done"]
    assert "".join(v["content"] for v in chat[:-1]) == "Fixture stream result."
    assert chat[-1]["isFallback"] is False and chat[-1]["timestamp"] > 0
    ask = events(p, "/api/ask", {"level": LEVEL, "question": "What does that mean?", "context": {"source": "chat"}})
    assert ask[-1] == {"type": "done", "isFallback": False}
    assert events(p, "/api/ask", {"level": LEVEL, "question": "fixture upstream fail"}) == [
        {"type": "error", "message": "ASK_UPSTREAM_UNAVAILABLE"}
    ]
    assert events(p, "/api/chat", chat_body("fixture upstream fail"))[-1]["isFallback"] is True
    assert events(p, "/api/chat", chat_body("fixture partial")) == [
        {"type": "delta", "content": "Partial fixture reply."}, {"type": "error", "message": "CHAT_FAILED"}
    ]

    Upstream.cancel_observed.clear()
    connection = http.client.HTTPConnection("127.0.0.1", p, timeout=4)
    connection.request("POST", "/api/chat", body=json.dumps(chat_body("fixture cancel")).encode(),
                       headers={"Content-Type": "application/json"})
    response = connection.getresponse()
    assert b"fixture cancellation check" in response.readline()
    response.close()
    connection.close()
    assert Upstream.cancel_observed.wait(2), "client abort did not visibly drop the mock upstream"

    result = obj(p, "/api/analyze", {"level": LEVEL, "userMessage": "I like tea.", "assistantMessage": "Nice."})
    assert result["translation"] == "User: 夹具翻译\nAI: 很好。" and result["isFallback"] is False, result
    Upstream.analysis_retry_calls = 0
    result = obj(p, "/api/analyze", {"level": LEVEL, "userMessage": "fixture analyze retry", "assistantMessage": "Nice."})
    assert result["isFallback"] is False and Upstream.analysis_retry_calls == 2
    for count in (3, 20):
        result = obj(p, "/api/fill-blank", {"level": LEVEL, "count": count, "focus": "mixed"})
        assert len(result["cards"]) == count == result["fallbackCount"] and result["isFallback"]
        assert len({card["id"] for card in result["cards"]}) == count
    assert obj(p, "/api/fill-blank", {"level": LEVEL, "count": 2}, 400)["error"].startswith("count")
    assert obj(p, "/api/fill-blank", {"level": LEVEL, "count": "5"}, 400)["error"].startswith("count")
    assert obj(p, "/api/fill-blank", {"level": "kindergarten", "count": 20, "focus": "grammar"}, 503) == {
        "error": "INSUFFICIENT_FILL_BLANK_CARDS", "requestedCount": 20, "availableCount": 5
    }
    first, second = "a1-sentence-svo", "a1-sentence-negative-question"
    for concept in (first, second):
        result = obj(p, "/api/learning-practice", {"conceptId": concept})
        assert result["isFallback"] and len(result["activities"]) == 5
    apply = next(item for item in result["activities"] if item["type"] == "apply")
    result = obj(p, "/api/learning-evaluate", {"conceptId": second, "activity": apply, "answer": "I like tea."})
    assert result["score"] == 83 and result["correct"] is True
    status, audio_headers, body = request(p, "/api/tts", {"text": "Hello", "language": "en-GB", "speed": 1})
    assert status == 200 and audio_headers["content-type"] == "audio/wav" and body == fake_audio()
    assert audio_headers["cache-control"] == "no-store"

    assert obj(p, "/api/learning-evaluate", {
        "conceptId": second, "activity": apply, "answer": "fixture upstream fail"
    }, 503) == {"error": "LEARNING_EVALUATION_FAILED"}
    assert obj(p, "/api/chat", {"padding": "a" * 1_048_576}, 413)["error"] == "BODY_TOO_LARGE"
    ai_routes = ("/api/chat", "/api/ask", "/api/analyze", "/api/fill-blank",
                 "/api/learning-practice", "/api/learning-evaluate")
    status, headers, _ = request(p, ai_routes[0], {})
    assert status == 400 and headers["ratelimit-limit"] == "30"
    remaining = int(headers["ratelimit-remaining"])
    assert remaining > 0
    for index in range(remaining):
        status, headers, _ = request(p, ai_routes[index % len(ai_routes)], {})
        assert status == 400 and int(headers["ratelimit-remaining"]) == remaining - index - 1
    for route in ai_routes:
        assert obj(p, route, {}, 429)["error"] == "TOO_MANY_REQUESTS"
    status, headers, _ = request(p, "/api/tts", {"text": "Hello", "language": "en-GB", "speed": 1})
    assert status == 200 and headers["ratelimit-limit"] == "120"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT / "backend/target/release/lingolevel")
    parser.add_argument("--browser", type=Path, help="Optional Chromium executable for isolated UI checks")
    args = parser.parse_args()
    with ThreadingHTTPServer(("127.0.0.1", 0), Upstream) as mock:
        worker = threading.Thread(target=mock.serve_forever, daemon=True)
        worker.start()
        try:
            with serve(args.binary.resolve(), mock.server_port, "openai", True) as p:
                checks(p, args.binary.resolve())
            print("HTTP smoke: 8 APIs, OpenAI mock, SSE cancellation, limits, fallback and audio OK")
            with serve(args.binary.resolve(), mock.server_port, "anthropic", False) as p:
                assert events(p, "/api/chat", chat_body())[-1]["isFallback"] is False
                assert obj(p, "/api/analyze", {"level": LEVEL, "userMessage": "I like tea."})["isFallback"] is False
                assert obj(p, "/api/tts", {"text": "hello"}, 503)["error"] == "TTS_UNAVAILABLE"
            print("HTTP smoke: Anthropic JSON/SSE and disabled TTS OK")
            if args.browser:
                with serve(args.binary.resolve(), mock.server_port, "openai", True) as p:
                    subprocess.run([
                        sys.executable, str(ROOT / "tests" / "browser_smoke.py"),
                        "--base-url", f"http://127.0.0.1:{p}", "--browser", str(args.browser.resolve())
                    ], check=True)
        finally:
            mock.shutdown()
            worker.join()


if __name__ == "__main__":
    main()
