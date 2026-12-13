import { basicSetup } from 'codemirror';
import { indentWithTab } from '@codemirror/commands';
import { javascript } from '@codemirror/lang-javascript';
import { HighlightStyle, syntaxHighlighting } from '@codemirror/language';
import { EditorState, Prec, StateEffect, StateField, type Extension } from '@codemirror/state';
import { Decoration, EditorView, keymap, type DecorationSet } from '@codemirror/view';
import { tags } from '@lezer/highlight';

export interface CodeEditorOptions {
    doc: string;
    onChange(text: string): void;
    /** Ctrl+S. */
    onSave(): void;
    /** Ctrl+Enter. */
    onRun(): void;
}

export interface CodeEditor {
    getDoc(): string;
    /** Replace the text, with a fresh undo history (another script). */
    setDoc(text: string): void;
    /** Tint one line (1-based), as for the line a run error names; null clears it. */
    markLine(line: number | null): void;
    focus(): void;
    destroy(): void;
}

const setErrorLine = StateEffect.define<number | null>();
const errorLine = StateField.define<DecorationSet>({
    create: () => Decoration.none,
    update(marks, tr) {
        let next = marks.map(tr.changes);
        for (const e of tr.effects) {
            if (!e.is(setErrorLine)) continue;
            const n = e.value;
            next = n && n <= tr.state.doc.lines ? Decoration.set([Decoration.line({ class: 'cm-error-line' }).range(tr.state.doc.line(n).from)]) : Decoration.none;
        }
        // An edit is the fix in progress: the old mark no longer says anything.
        return tr.docChanged ? Decoration.none : next;
    },
    provide: (f) => EditorView.decorations.from(f),
});

// Colors come from CSS variables the panel sets per theme shade, so the editor follows the app's theme.
const highlight = HighlightStyle.define([
    { tag: [tags.keyword, tags.controlKeyword, tags.operatorKeyword, tags.definitionKeyword, tags.moduleKeyword], color: 'var(--vs-kw)' },
    { tag: [tags.string, tags.special(tags.string), tags.regexp], color: 'var(--vs-str)' },
    { tag: [tags.number, tags.bool, tags.null, tags.atom], color: 'var(--vs-num)' },
    { tag: [tags.comment, tags.lineComment, tags.blockComment], color: 'var(--vs-com)', fontStyle: 'italic' },
    { tag: [tags.function(tags.variableName), tags.function(tags.propertyName)], color: 'var(--vs-fn)' },
    { tag: [tags.propertyName], color: 'var(--vs-prop)' },
    { tag: [tags.typeName, tags.className], color: 'var(--vs-type)' },
    { tag: [tags.operator, tags.punctuation, tags.bracket], color: 'var(--vs-punct)' },
]);

const theme = EditorView.theme({
    '&': { height: '100%', color: 'var(--vela-fg-bright)', backgroundColor: 'transparent', fontSize: '12.5px' },
    '&.cm-focused': { outline: 'none' },
    '.cm-scroller': { fontFamily: '"IBM Plex Mono", ui-monospace, Consolas, monospace', lineHeight: '1.6' },
    '.cm-content': { caretColor: 'var(--vela-fg-bright)' },
    '.cm-cursor, .cm-dropCursor': { borderLeftColor: 'var(--vela-fg-bright)' },
    '.cm-gutters': { backgroundColor: 'transparent', color: 'var(--vela-fg-muted)', border: 'none' },
    '.cm-lineNumbers .cm-gutterElement': { padding: '0 10px 0 12px' },
    '.cm-activeLine': { backgroundColor: 'color-mix(in srgb, var(--vela-accent, #2962ff) 7%, transparent)' },
    '.cm-activeLineGutter': { backgroundColor: 'transparent', color: 'var(--vela-fg-bright)' },
    '&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground, ::selection': {
        backgroundColor: 'color-mix(in srgb, var(--vela-accent, #2962ff) 28%, transparent)',
    },
    '.cm-matchingBracket': { backgroundColor: 'color-mix(in srgb, var(--vela-accent, #2962ff) 22%, transparent)', outline: 'none' },
    '.cm-error-line': { backgroundColor: 'color-mix(in srgb, var(--vela-danger, #f23645) 16%, transparent)' },
    '.cm-tooltip, .cm-panels': { backgroundColor: 'var(--vela-surface, #1e222d)', color: 'var(--vela-fg)', border: '1px solid var(--vela-border)' },
    '.cm-tooltip-autocomplete > ul > li[aria-selected]': { backgroundColor: 'var(--vela-active)', color: 'var(--vela-fg-bright)' },
    '.cm-panel input, .cm-panel button': { color: 'inherit' },
    '.cm-foldPlaceholder': { backgroundColor: 'var(--vela-surface-sunken)', border: 'none', color: 'var(--vela-fg-muted)' },
});

/** A JavaScript editor: line numbers, highlighting, undo, search, bracket matching and folding. */
export function createCodeEditor(parent: HTMLElement, opts: CodeEditorOptions): CodeEditor {
    const extensions: Extension[] = [
        // Ahead of the basic setup's keys: Ctrl+Enter would otherwise insert a line.
        Prec.highest(
            keymap.of([
                { key: 'Mod-s', preventDefault: true, run: () => (opts.onSave(), true) },
                { key: 'Mod-Enter', run: () => (opts.onRun(), true) },
            ]),
        ),
        basicSetup,
        keymap.of([indentWithTab]),
        javascript(),
        syntaxHighlighting(highlight),
        theme,
        errorLine,
        EditorView.updateListener.of((u) => {
            if (u.docChanged) opts.onChange(u.state.doc.toString());
        }),
    ];
    const view = new EditorView({ doc: opts.doc, extensions, parent });
    // The chart's shortcuts must not fire while typing code, in the text or the search panel.
    view.dom.addEventListener('keydown', (e) => e.stopPropagation());
    return {
        getDoc: () => view.state.doc.toString(),
        setDoc(text) {
            view.setState(EditorState.create({ doc: text, extensions }));
        },
        markLine(line) {
            view.dispatch({ effects: setErrorLine.of(line) });
            if (line && line <= view.state.doc.lines) view.dispatch({ effects: EditorView.scrollIntoView(view.state.doc.line(line).from, { y: 'center' }) });
        },
        focus: () => view.focus(),
        destroy: () => view.destroy(),
    };
}
