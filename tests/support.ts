export async function eventually<T>(read: () => Promise<T>, matches: (value: T) => boolean, description: string, timeout = 5_000): Promise<T> {
  const end = Date.now() + timeout;
  let value: T;
  do {
    value = await read();
    if (matches(value)) return value;
    await Bun.sleep(50);
  } while (Date.now() < end);
  throw new Error(`Timed out waiting for ${description}. Last value: ${JSON.stringify(value)}`);
}
