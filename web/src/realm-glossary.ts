import glossary from './realm-glossary.json' with { type: 'json' };

export interface GlossaryEntry {
  term: string;
  meaning: string;
  aliases?: string;
}

export const GLOSSARY: readonly GlossaryEntry[] = glossary;

const fold = (text: string) => text.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();
const indexed = GLOSSARY.map(entry => ({ entry, terms: fold(entry.term), text: fold(`${entry.term} ${entry.aliases ?? ''} ${entry.meaning}`) }));

export function searchGlossary(query: string): readonly GlossaryEntry[] {
  const words = fold(query).match(/[a-z0-9]+/g) ?? [];
  if (!words.length) return GLOSSARY;
  return indexed.filter(item => words.every(word => item.text.includes(word)))
    .sort((a, b) => Number(words.every(word => b.terms.includes(word))) - Number(words.every(word => a.terms.includes(word))))
    .map(item => item.entry);
}
