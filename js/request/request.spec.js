import { describe, it, vi, expect, beforeEach, afterEach } from 'vitest'
import { fireAction } from './index'

// The wire payload is the contract between the vendored browser runtime and the Rust server.
// This spec pins the parts the server reads: the CSRF token, every component field, the JSON
// content type, and the `X-Livewire` header.
describe('Request System', () => {
    beforeEach(() => {
        window.livewireScriptConfig = { csrf: 'test-csrf-token', uri: '/livewire/update' }
    })

    afterEach(() => {
        delete window.livewireScriptConfig
        delete global.fetch
    })

    it('sends the token, all three component fields, and the update headers', async () => {
        // Never settles: the payload is asserted before any response handling runs.
        global.fetch = vi.fn(() => new Promise(() => {}))

        let component = createComponent()

        fireAction(component, 'increment', [2], {})

        await new Promise(resolve => setTimeout(resolve, 25))

        expect(global.fetch).toHaveBeenCalledTimes(1)

        let [uri, options] = global.fetch.mock.calls[0]

        expect(uri).toBe('/livewire/update')
        expect(options.method).toBe('POST')
        expect(options.headers).toEqual({
            'Content-type': 'application/json',
            'X-Livewire': '1',
        })

        let payload = JSON.parse(options.body)

        expect(payload._token).toBe('test-csrf-token')
        expect(payload.components).toHaveLength(1)

        let [message] = payload.components

        expect(Object.keys(message).sort()).toEqual(['calls', 'snapshot', 'updates'])
        expect(message.snapshot).toBe('{"memo":{"id":"1"}}')
        expect(message.updates).toEqual({ count: 1 })
        expect(message.calls).toEqual([
            { method: 'increment', params: [2], metadata: {} },
        ])
    })
})

function createComponent() {
    return {
        id: '1',

        snapshot: { memo: { id: '1' } },

        // No nested components in this fixture.
        getDeepChildrenWithBindings(callback) {
            return []
        },

        getUpdates() {
            return { count: 1 }
        },

        getEncodedSnapshotWithLatestChildrenMergedIn() {
            return '{"memo":{"id":"1"}}'
        },
    }
}
