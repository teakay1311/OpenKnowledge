/** Runtime-only receipts. Distinct segments of one session must never replace each other. */
export class DeferredPauses<T extends { generation: string; sessionId: string }> {
  private entries = new Map<string, Set<T>>();
  constructor(private currentGeneration: () => string | null) {}
  private key(context: T): string { return `${context.generation}:${context.sessionId}`; }
  add(context: T): boolean {
    if (context.generation !== this.currentGeneration()) return false;
    const key = this.key(context);
    const bucket = this.entries.get(key) ?? new Set<T>();
    bucket.add(context); this.entries.set(key, bucket);
    return true;
  }
  remove(context: T): void {
    const key = this.key(context), bucket = this.entries.get(key);
    bucket?.delete(context);
    if (bucket?.size === 0) this.entries.delete(key);
  }
  list(sessionId: string): T[] {
    return [...(this.entries.get(`${this.currentGeneration()}:${sessionId}`) ?? [])];
  }
  clear(): void { this.entries.clear(); }
}
