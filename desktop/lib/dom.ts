type Tag = keyof HTMLElementTagNameMap;

/**
 * A new element: `props` is its class name, or properties to assign (`className`, `type`,
 * `textContent`…); `children` are appended.
 */
export function el<K extends Tag>(tag: K, props: string | Partial<HTMLElementTagNameMap[K]> = {}, ...children: Array<Node | string>): HTMLElementTagNameMap[K] {
    const node = document.createElement(tag);
    if (typeof props === 'string') {
        if (props) node.className = props;
    } else {
        Object.assign(node, props);
    }
    node.append(...children.filter((c) => c !== ''));
    return node;
}

/** Sets attributes that have no property of their own (`role`, `aria-*`, `data-*`) and returns the element. */
export function attrs<E extends Element>(node: E, values: Record<string, string>): E {
    for (const [name, value] of Object.entries(values)) node.setAttribute(name, value);
    return node;
}
