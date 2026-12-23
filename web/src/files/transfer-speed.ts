/**
 * 传输速率估算器：基于滑动时间窗口平滑计算字节/秒，避免瞬时抖动。
 *
 * - 只对处于活动状态的传输记录采样；暂停/完成/失败时清除历史；
 * - 采样跨度不足 `minSpanMs` 时不显示速率，避免首块瞬时尖峰；
 * - 超过 `staleMs` 无新字节推进时速率归零（不显示过时的旧速率）。
 */

interface Sample {
  timeMs: number
  bytes: number
}

export interface SpeedTrackerOptions {
  /** 滑动窗口时长（毫秒），默认 6000。 */
  windowMs?: number
  /** 开始展示速率所需的最小采样跨度（毫秒），默认 500。 */
  minSpanMs?: number
  /** 无进展超时（毫秒），超过后不再展示速率，默认 15000。 */
  staleMs?: number
}

export interface ActiveTransferSample {
  id: string
  bytes: number
}

export class TransferSpeedTracker {
  private readonly windowMs: number
  private readonly minSpanMs: number
  private readonly staleMs: number
  private readonly history = new Map<string, Sample[]>()

  constructor(options: SpeedTrackerOptions = {}) {
    this.windowMs = options.windowMs ?? 6_000
    this.minSpanMs = options.minSpanMs ?? 500
    this.staleMs = options.staleMs ?? 15_000
  }

  /**
   * 同步当前全部活动传输的已传字节数，返回每个活动传输的估算速率（字节/秒；不可用时为 null）。
   */
  update(
    active: ActiveTransferSample[],
    nowMs: number = Date.now(),
  ): Map<string, number | null> {
    const activeIds = new Set(active.map((entry) => entry.id))
    for (const id of this.history.keys()) {
      if (!activeIds.has(id)) {
        this.history.delete(id)
      }
    }

    const speeds = new Map<string, number | null>()
    for (const entry of active) {
      const bytes = Math.max(0, entry.bytes)
      let samples = this.history.get(entry.id)
      if (!samples || samples.length === 0) {
        samples = [{ timeMs: nowMs, bytes }]
        this.history.set(entry.id, samples)
        speeds.set(entry.id, null)
        continue
      }

      const last = samples[samples.length - 1]
      if (bytes < last.bytes || nowMs < last.timeMs) {
        // 重试/重置或时钟回拨：重新起算。
        samples = [{ timeMs: nowMs, bytes }]
        this.history.set(entry.id, samples)
        speeds.set(entry.id, null)
        continue
      }

      if (bytes > last.bytes) {
        samples.push({ timeMs: nowMs, bytes })
      }

      const cutoff = nowMs - this.windowMs
      while (samples.length > 2 && samples[1].timeMs <= cutoff) {
        samples.shift()
      }

      const latest = samples[samples.length - 1]
      const oldest = samples[0]
      if (nowMs - latest.timeMs > this.staleMs) {
        speeds.set(entry.id, null)
        continue
      }

      const deltaBytes = latest.bytes - oldest.bytes
      const elapsedMs = nowMs - oldest.timeMs
      if (deltaBytes <= 0 || elapsedMs < this.minSpanMs) {
        speeds.set(entry.id, null)
        continue
      }

      speeds.set(entry.id, (deltaBytes * 1000) / elapsedMs)
    }

    return speeds
  }
}
