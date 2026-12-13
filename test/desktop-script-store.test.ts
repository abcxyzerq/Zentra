// @vitest-environment jsdom
import { beforeEach, describe, expect, it } from 'vitest';
import { createScriptStore, isStrategy, scriptIndicatorId } from '../desktop/shell/script-store';

beforeEach(() => localStorage.clear());

describe('script store', () => {
    it('loads scripts saved before favorites and drafts existed', () => {
        localStorage.setItem('zentra.scripts', JSON.stringify([{ id: 'a', name: 'My EMA', source: 'x' }, { junk: true }]));
        const store = createScriptStore();
        expect(store.list()).toEqual([{ id: 'a', name: 'My EMA', source: 'x' }]);
        expect(store.draft('a')).toBeUndefined();
    });

    it('keeps a draft until the script is saved', () => {
        const store = createScriptStore();
        store.save({ id: 'a', name: 'A', source: 'one' });
        store.setDraft('a', 'two');
        expect(createScriptStore().draft('a')).toBe('two');
        expect(store.get('a')!.source).toBe('one');
        store.save({ ...store.get('a')!, source: 'two' });
        expect(store.draft('a')).toBeUndefined();
        expect(store.get('a')!.updatedAt).toBeGreaterThan(0);
        expect(createScriptStore().get('a')!.source).toBe('two');
    });

    it('marks agent scripts and drops the mark once the user saves', () => {
        const store = createScriptStore();
        store.save({ id: 'a', name: 'A', source: 'one' }, 'agent');
        expect(createScriptStore().get('a')!.author).toBe('agent');
        store.save({ ...store.get('a')!, source: 'x' });
        expect(store.get('a')!.author).toBeUndefined();
        expect('author' in store.get('a')!).toBe(false);
    });

    it('renames a script without dropping its draft', () => {
        const store = createScriptStore();
        store.save({ id: 'a', name: 'A', source: 'one' });
        store.setDraft('a', 'two');
        store.rename('a', 'Renamed');
        expect(store.get('a')).toMatchObject({ name: 'Renamed', source: 'one' });
        expect(store.draft('a')).toBe('two');
    });

    it('lists favorites first, then by name, and tells listeners', () => {
        const store = createScriptStore();
        let changes = 0;
        store.on(() => (changes += 1));
        store.save({ id: 'b', name: 'Beta', source: '' });
        store.save({ id: 'a', name: 'Alpha', source: '' });
        store.save({ id: 'c', name: 'Gamma', source: '' });
        store.setFavorite('c', true);
        expect(store.list().map((s) => s.name)).toEqual(['Gamma', 'Alpha', 'Beta']);
        expect(changes).toBe(4);
    });

    it('removes a script with its draft, and ignores drafts of unknown scripts', () => {
        const store = createScriptStore();
        store.save({ id: 'a', name: 'A', source: '' });
        store.setDraft('a', 'edit');
        store.setDraft('ghost', 'edit');
        store.remove('a');
        expect(store.list()).toEqual([]);
        expect(store.draft('a')).toBeUndefined();
        expect(createScriptStore().list()).toEqual([]);
    });

    it('holds an open request until a panel takes it', () => {
        const store = createScriptStore();
        const seen: Array<string | null> = [];
        store.open('a');
        expect(store.takeOpen()).toEqual({ id: 'a' });
        expect(store.takeOpen()).toBeUndefined();
        store.onOpen((id) => seen.push(id));
        store.open(null);
        expect(seen).toEqual([null]);
    });

    it('tells strategies from indicators', () => {
        expect(isStrategy("strategy('MA cross', { overlay: true });")).toBe(true);
        expect(isStrategy("indicator('My EMA');")).toBe(false);
        expect(scriptIndicatorId('a')).toBe('script:a');
    });
});
