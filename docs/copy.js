// A copy button on every code block, so a snippet can be pasted without selecting it.
(() => {
  const label = (button, text) => {
    button.textContent = text
    setTimeout(() => {
      button.textContent = 'Copy'
    }, 1600)
  }

  const add = (pre) => {
    const code = pre.querySelector('code')
    if (!code) return
    const button = document.createElement('button')
    button.type = 'button'
    button.className = 'code-copy'
    button.setAttribute('aria-label', 'Copy code')
    button.textContent = 'Copy'
    button.addEventListener('click', async () => {
      const text = code.textContent ?? ''
      try {
        await navigator.clipboard.writeText(text)
        label(button, 'Copied')
      } catch {
        const range = document.createRange()
        range.selectNodeContents(code)
        const selection = getSelection()
        selection?.removeAllRanges()
        selection?.addRange(range)
        label(button, 'Press ⌘C')
      }
    })
    pre.prepend(button)
  }

  for (const pre of document.querySelectorAll('pre')) add(pre)
})()
