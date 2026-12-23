import { describe, expect, it } from 'vitest'

import { formatSpeed } from './format'
import { TransferSpeedTracker } from './transfer-speed'

describe('TransferSpeedTracker', () => {
  it('按滑动窗口平滑计算速率并在跨度不足时返回 null', () => {
    const tracker = new TransferSpeedTracker({
      windowMs: 6_000,
      minSpanMs: 500,
      staleMs: 15_000,
    })

    // 首次采样：没有时间跨度，不展示速率。
    expect(tracker.update([{ id: 'job-1', bytes: 0 }], 1_000).get('job-1')).toBeNull()
    // 200ms 后有进展但跨度不足 minSpanMs。
    expect(
      tracker.update([{ id: 'job-1', bytes: 500_000 }], 1_200).get('job-1'),
    ).toBeNull()
    // 1 秒后共传 2 MiB -> 2 MiB/s。
    const speed1 = tracker
      .update([{ id: 'job-1', bytes: 2 * 1024 * 1024 }], 2_000)
      .get('job-1')
    expect(speed1).toBeCloseTo(2 * 1024 * 1024, -2)

    // 超过 staleMs 无进展时返回 null。
    expect(
      tracker
        .update([{ id: 'job-1', bytes: 2 * 1024 * 1024 }], 18_000)
        .get('job-1'),
    ).toBeNull()
  })

  it('增量备份跳过未变化文件时以初始字节为基线，不产生虚高速率', () => {
    const tracker = new TransferSpeedTracker()
    // 进入 running 时已有 500 MiB 未变化文件计入 completedBytes。
    const initial = 500 * 1024 * 1024
    expect(
      tracker.update([{ id: 'job-1', bytes: initial }], 10_000).get('job-1'),
    ).toBeNull()
    // 2 秒内实际新上传 4 MiB -> 2 MiB/s。
    const speed = tracker
      .update([{ id: 'job-1', bytes: initial + 4 * 1024 * 1024 }], 12_000)
      .get('job-1')
    expect(speed).toBeCloseTo(2 * 1024 * 1024, -2)
  })

  it('字节回退或传输结束后重置历史', () => {
    const tracker = new TransferSpeedTracker()
    tracker.update([{ id: 'job-1', bytes: 0 }], 1_000)
    tracker.update([{ id: 'job-1', bytes: 2_000_000 }], 2_000)
    // 重试导致字节重置。
    expect(
      tracker.update([{ id: 'job-1', bytes: 100 }], 3_000).get('job-1'),
    ).toBeNull()
    // 任务从活动列表移除后被清理。
    expect(tracker.update([], 4_000).size).toBe(0)
  })
})

describe('formatSpeed', () => {
  it('按与 formatBytes 一致的单位格式化速率', () => {
    expect(formatSpeed(0)).toBe('0 B/s')
    expect(formatSpeed(512)).toBe('512 B/s')
    expect(formatSpeed(512 * 1024)).toBe('512 KiB/s')
    expect(formatSpeed(2.2 * 1024 * 1024)).toBe('2.2 MiB/s')
  })
})
