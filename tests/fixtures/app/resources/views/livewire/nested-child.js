// The nested child's browser module, loaded when the child mounts.
export function run() {
    this.el.dataset.childModule = 'loaded'
}
