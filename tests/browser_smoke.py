"""Exercise the built app against the isolated Rust + loopback fixtures in smoke.py."""
import argparse
import json
from pathlib import Path
from urllib.parse import urlsplit

from playwright.sync_api import expect, sync_playwright


CHAT = "lingolevel_chat_session"
COURSE = "lingolevel_system_learning"
WORKSPACE = "lingolevel_current_workspace"
THEME = "lingolevel_theme"


def seeded_storage(origin):
    """Seed an existing saved conversation snapshot to verify session hydration."""
    session = {
        "version": 1, "scenarioId": "free_chat", "diversitySeed": 1,
        "messages": [
            {"id": "prior-u", "role": "user", "content": "Old question.", "timestamp": 1},
            {"id": "prior-a", "role": "assistant", "content": "Recovered answer.", "timestamp": 2},
        ],
        "analysisHistory": [], "selectedAnalysisIndex": 0,
    }
    data = {WORKSPACE: json.dumps("chat"), CHAT: json.dumps(session), THEME: "dark"}
    return {"cookies": [], "origins": [{"origin": origin, "localStorage": [
        {"name": name, "value": value} for name, value in data.items()
    ]}]}


def send(page, text):
    """Use the actual composer and wait for the POST response to terminate."""
    page.get_by_placeholder("在此作答").fill(text)
    with page.expect_response(lambda res: res.url.endswith("/api/chat")) as exchange:
        page.get_by_role("button", name="发送消息", exact=True).click()
    response = exchange.value
    assert response.ok and response.headers["content-type"].startswith("text/event-stream")
    # Chromium may discard a streaming body before CDP can retrieve it. Wait for
    # the app's own commit, which skips in-flight snapshots; smoke.py checks frames.
    page.wait_for_function("""([key, text]) => {
        const messages = JSON.parse(localStorage.getItem(key))?.messages;
        const reply = messages?.at(-1);
        return messages?.at(-2)?.content === text && reply?.role === 'assistant' && !reply.streaming;
    }""", arg=[CHAT, text])
    return page.evaluate("key => JSON.parse(localStorage[key]).messages.at(-1)", CHAT)


def complete_lesson(page, title, concept):
    """Answer the entire fixed set in order, including both construction activities."""
    with page.expect_response(lambda res: res.url.endswith("/api/learning-practice")) as exchange:
        page.get_by_role("button", name=title).click()
    response = exchange.value
    assert response.request.post_data_json["conceptId"] == concept
    practice = response.json()
    assert practice["isFallback"] and len(practice["activities"]) == 5
    page.get_by_role("button", name="开始 本课固定校验题").click()
    for number, item in enumerate(practice["activities"], start=1):
        expect(page.get_by_text(f"本课固定校验题 {number} / 5", exact=True)).to_be_visible()
        kind = item["type"]
        if kind == "choice":
            page.get_by_role("button").filter(has_text=item["options"][item["answer"]]).click()
        elif kind == "order":
            for token in item["answer"]:
                page.get_by_role("button", name=token, exact=True).click()
        elif kind == "input":
            page.get_by_placeholder(item["hint"]).fill(item["answers"][0])
        else:
            assert kind == "apply"
            page.get_by_placeholder("写下你自己的表达").fill(item["modelAnswer"])
        page.get_by_role("button", name="交给 AI 评价" if kind == "apply" else "检查答案", exact=True).click()
        expect(page.get_by_text("已达到本项要求", exact=True)).to_be_visible()
        page.get_by_role("button", name="下一题" if number < 5 else "完成本课", exact=True).click()
    expect(page.get_by_role("heading", name="本课已达到掌握标准")).to_be_visible()
    page.wait_for_function("([key,id]) => JSON.parse(localStorage[key]).progress[id]?.status === 'completed'",
                           arg=[COURSE, concept])
    progress = page.evaluate("([key,id]) => JSON.parse(localStorage[key]).progress[id]", [COURSE, concept])
    assert progress["constructionScore"] == 100 and progress["applicationScore"] == 83
    page.get_by_role("button", name="返回课程", exact=True).first.click()


def desktop(page):
    """Check real theme changes, stream terminal states and tutor data separation."""
    expect(page.locator('[data-message-id="prior-a"]')).to_have_text("Recovered answer.")
    expect(page.get_by_role("heading", name="学习反馈")).to_be_visible()
    expect(page.locator("html.dark")).to_have_count(1)
    before = page.locator("#app").evaluate("el => getComputedStyle(el).backgroundColor")
    page.get_by_role("button", name="切换浅色模式").click()
    expect(page.locator("html.dark")).to_have_count(0)
    assert page.locator("#app").evaluate("el => getComputedStyle(el).backgroundColor") != before
    assert page.evaluate("key => localStorage[key]", THEME) == "light"

    analyses = []
    page.on("request", lambda req: analyses.append(req.post_data_json["userMessage"])
            if req.url.endswith("/api/analyze") else None)
    reply = send(page, "Ordinary greeting.")
    assert reply["content"] == "Fixture stream result." and not reply.get("isFallback")
    expect(page.locator("[data-msg-bubble]").last).to_have_text("Fixture stream result.")
    expect(page.locator('p').filter(has_text='夹具翻译')).to_be_visible()
    reply = send(page, "fixture partial")
    assert reply["interrupted"] and not reply.get("isFallback")
    expect(page.locator("[data-msg-bubble]").last).to_have_text("Partial fixture reply.")
    expect(page.get_by_text("教师 · 回复中断", exact=True)).to_be_visible()
    reply = send(page, "fixture upstream fail")
    assert reply["isFallback"] is True
    expect(page.get_by_text("教师 · 备用回复", exact=True)).to_be_visible()
    messages = page.evaluate("key => JSON.parse(localStorage[key]).messages", CHAT)
    assert [msg.get("interrupted", False) for msg in messages[-5::2]] == [False, True, False]
    assert "fixture partial" not in analyses

    page.get_by_role("button", name="打开答疑助手").click()
    question = page.get_by_placeholder("问：为什么这样用")
    question.fill("Private chat draft")
    page.get_by_role("button", name="系统学习：按课程掌握新知识").click()
    expect(question).not_to_be_visible()
    page.get_by_role("button", name="打开答疑助手").click()
    expect(question).to_have_value("")
    question.fill("What is the goal?")
    with page.expect_request(lambda req: req.url.endswith("/api/ask")) as asking:
        page.get_by_role("button", name="发送答疑问题").click()
    request = asking.value.post_data_json
    assert request["context"]["source"] == "learning" and not request["history"]
    assert "Recovered answer." not in json.dumps(request)
    expect(page.get_by_role("complementary", name="答疑助手")).to_contain_text("Fixture stream result.")
    page.keyboard.press("Escape")

    page.get_by_role("button", name="打开课程目录", exact=True).click()
    complete_lesson(page, "主语、动作与宾语", "a1-sentence-svo")
    complete_lesson(page, "简单否定与疑问", "a1-sentence-negative-question")


def mobile(page):
    """Exercise the same app at phone width from empty browser storage."""
    page.get_by_role("button", name="对话练习：自由表达与交流").click()
    page.emulate_media(color_scheme="dark")
    expect(page.locator("html.dark")).to_have_count(1)
    assert page.evaluate("key => localStorage.getItem(key)", THEME) is None
    send(page, "A mobile greeting.")
    expect(page.locator("[data-msg-bubble]").last).to_have_text("Fixture stream result.")
    page.get_by_role("button", name="打开旁批反馈").click()
    expect(page.get_by_role("dialog")).to_contain_text("夹具翻译")
    page.get_by_role("button", name="关闭面板").click()
    page.get_by_role("button", name="填词练习：自由生成与快速测试").click()
    page.get_by_label("句子数量").select_option("3")
    page.get_by_role("button", name="生成 3 张句子卡片").click()
    expect(page.get_by_text("第 1 / 3 题", exact=True)).to_be_visible()
    page.get_by_role("button", name="查看答案", exact=True).click()
    page.get_by_role("button", name="下一题", exact=True).click()
    expect(page.get_by_text("第 2 / 3 题", exact=True)).to_be_visible()
    page.wait_for_function("JSON.parse(localStorage.lingolevel_fill_blank_session).currentIndex === 1")
    page.reload()
    expect(page.get_by_text("第 2 / 3 题", exact=True)).to_be_visible()
    assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")


def main():
    """Use fresh, nonpersistent contexts and refuse network traffic outside the fixture."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--base-url", required=True)
    parser.add_argument("--browser", type=Path, required=True)
    args = parser.parse_args()
    origin = args.base_url.rstrip("/")
    parts = urlsplit(origin)
    if parts.hostname != "127.0.0.1" or not parts.port or origin != f"http://127.0.0.1:{parts.port}":
        parser.error("Expected the HTTP loopback origin supplied by smoke.py")

    errors = []

    def local_only(route):
        if route.request.url.startswith(origin + "/"):
            route.continue_()
        else:
            errors.append("Unexpected non-fixture request")
            route.abort()

    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(executable_path=str(args.browser), args=["--no-proxy-server"])
        for check, width in ((desktop, 1366), (mobile, 390)):
            phone = check is mobile
            context = browser.new_context(
                viewport={"width": width, "height": 844}, is_mobile=phone, has_touch=phone,
                color_scheme="light", service_workers="block",
                storage_state=None if phone else seeded_storage(origin),
            )
            context.route("**/*", local_only)
            page = context.new_page()
            page.set_default_timeout(12000)
            page.on("pageerror", lambda error: errors.append(str(error)))
            page.on("console", lambda msg: errors.append(msg.text) if msg.text.startswith("CSP violation:") else None)
            page.add_init_script("""
                document.addEventListener('securitypolicyviolation', event =>
                  console.error('CSP violation: ' + event.violatedDirective));
            """)
            page.goto(origin)
            check(page)
            context.close()
            assert not errors, errors
            print(f"Browser smoke: {check.__name__} ({width}px) OK")
        browser.close()


if __name__ == "__main__":
    main()
