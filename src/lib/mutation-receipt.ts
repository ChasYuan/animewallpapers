/** 修改回执只接受本次已审阅范围内的数量；异常值不能作为成功反馈。 */
export function mutationCount(value: unknown, maximum: number): number | null {
  return Number.isSafeInteger(maximum) && maximum >= 0
    && typeof value === 'number' && Number.isSafeInteger(value) && value >= 0 && value <= maximum
    ? value : null;
}
