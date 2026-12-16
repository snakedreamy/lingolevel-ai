import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'
import { renderToStaticMarkup } from 'react-dom/server'
import { renderMarkdown } from './markdown'

if (process.argv[2] === '--render') {
  assert.equal(renderToStaticMarkup(renderMarkdown('')), '')
  assert.match(renderToStaticMarkup(renderMarkdown('**bold**')), /<strong\b[^>]*>bold<\/strong>/)

  const safe = renderToStaticMarkup(renderMarkdown('<img src=x onerror=alert(1)> **ok**'))
  assert.ok(safe.includes('&lt;img'))
  assert.doesNotMatch(safe, /<img\b/i)
  for (const url of ['javascript:alert', 'data:text/html,test', '//example.com', 'file:///tmp/x', '/relative']) {
    assert.doesNotMatch(renderToStaticMarkup(renderMarkdown('[link](' + url + ')')), /<a\b/i, url)
  }
  for (const url of ['https://example.com', 'http://example.com', 'mailto:example@example.com']) {
    const html = renderToStaticMarkup(renderMarkdown('[link](' + url + ')'))
    assert.ok(html.includes('href="' + url + '"') && html.includes('rel="noreferrer"'), url)
  }

  for (const fence of ['```', '```js', '```c++', '```c#', '```python title=x', '```typescript title="two words"']) {
    for (const closed of [true, false]) {
      for (const newline of ['\n', '\r\n']) {
        const lines = ['Before', fence, 'first <tag>', '', 'last **literal**']
        if (closed) lines.push('```', 'After')
        else lines.push('unfinished tail')
        const html = renderToStaticMarkup(renderMarkdown(lines.join(newline)))
        const label = `${fence}, closed=${closed}, newline=${JSON.stringify(newline)}`
        assert.match(html, /<p\b[^>]*>Before<\/p>/, label)
        assert.ok(html.includes(`<code>first &lt;tag&gt;\n\nlast **literal**${closed ? '' : '\nunfinished tail'}</code></pre>`), label)
        assert.equal((html.match(/<pre\b/g) ?? []).length, 1, label)
        if (closed) assert.match(html, /<p\b[^>]*>After<\/p>/, label)
      }
    }
  }
  assert.match(renderToStaticMarkup(renderMarkdown('Before\n```c++')), /<code><\/code><\/pre>$/)
} else {
  // A synchronous parser loop would also block an in-process timeout.
  const result = spawnSync(process.execPath, [
    '--import', import.meta.resolve('tsx'), fileURLToPath(import.meta.url), '--render',
  ], { encoding: 'utf8', timeout: 5000, killSignal: 'SIGKILL' })
  assert.ifError(result.error)
  assert.equal(result.status, 0, result.stderr || result.stdout)
  console.log('Markdown render self-test OK (5s process timeout)')
}
