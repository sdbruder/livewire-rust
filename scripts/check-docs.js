// Checks the internal links of the static documentation site.
//
// Usage: bun scripts/check-docs.js [docs directory]
// Exit status 1 when a relative link or a #fragment names something that does not exist.

const fs = require('fs')
const path = require('path')

const root = path.resolve(process.argv[2] || 'docs')
const pages = fs.readdirSync(root).filter((file) => file.endsWith('.html'))
const problems = []

function exists(target) {
    return fs.existsSync(path.join(root, target))
}

for (const page of pages) {
    const html = fs.readFileSync(path.join(root, page), 'utf8')

    for (const match of html.matchAll(/(?:href|src)="([^"]+)"/g)) {
        const raw = match[1]

        if (/^(?:[a-z]+:|#)/i.test(raw)) continue

        const [file, fragment] = raw.split('#')
        const target = file.split('?')[0]
        if (!target) continue

        if (!exists(target)) {
            problems.push(`${page}: ${raw} names a missing file`)
            continue
        }

        if (fragment && target.endsWith('.html')) {
            const body = fs.readFileSync(path.join(root, target), 'utf8')
            if (!body.includes(`id="${fragment}"`)) {
                problems.push(`${page}: ${raw} names a missing id`)
            }
        }
    }
}

if (problems.length) {
    console.error(problems.join('\n'))
    process.exit(1)
}

console.log(`docs: ${pages.length} pages, links ok`)
