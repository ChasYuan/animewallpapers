import type { PreviewPriority } from './contracts';

interface Task {
  priority: PreviewPriority;
  urgent: boolean;
  controller: AbortController;
  run: (signal: AbortSignal) => Promise<void>;
  publish: () => void;
  failed: (cause: unknown) => void;
}

export interface PreviewJob {
  setPriority(priority: PreviewPriority): void;
  cancel(): void;
}

export interface PreviewQueueSnapshot {
  tasks: number;
  waiting: number;
  running: number;
  ready: number;
  cancelledRunning: number;
  frameScheduled: boolean;
}

export class PreviewQueue {
  private readonly tasks = new Set<Task>();
  private waiting: Task[] = [];
  private readonly running = new Set<Task>();
  private ready: Task[] = [];
  private frame: number | null = null;
  private readonly requestFrame: (callback: () => void) => number;
  private readonly cancelFrame: (id: number) => void;

  constructor(
    requestFrame: (callback: () => void) => number = (callback) => requestAnimationFrame(callback),
    cancelFrame: (id: number) => void = (id) => cancelAnimationFrame(id),
  ) {
    this.requestFrame = requestFrame;
    this.cancelFrame = cancelFrame;
  }

  snapshot(): PreviewQueueSnapshot {
    return {
      tasks: this.tasks.size, waiting: this.waiting.length, running: this.running.size,
      ready: this.ready.length,
      cancelledRunning: [...this.running].filter(task => task.controller.signal.aborted).length,
      frameScheduled: this.frame !== null,
    };
  }

  enqueue(priority: PreviewPriority, run: Task['run'], publish: Task['publish'], failed: Task['failed'], urgent = false): PreviewJob {
    if (this.tasks.size >= 512) {
      if (urgent) {
        let victimIndex = -1;
        for (let i = this.waiting.length - 1; i >= 0; i--) {
          if (this.waiting[i].priority === 'prefetch' && !this.waiting[i].urgent) {
            victimIndex = i;
            break;
          }
        }
        if (victimIndex >= 0) {
          const [victim] = this.waiting.splice(victimIndex, 1);
          this.tasks.delete(victim);
          victim.controller.abort();
          victim.failed({ code: 'busy' });
        }
      }
      if (this.tasks.size >= 512) throw new Error('预览任务队列已满');
    }
    const task: Task = { priority, urgent, run, publish, failed, controller: new AbortController() };
    this.tasks.add(task);
    this.waiting.push(task);
    this.pump();
    return {
      setPriority: (value) => { task.priority = value; this.pump(); },
      cancel: () => {
        task.controller.abort();
        this.waiting = this.waiting.filter((item) => item !== task);
        this.ready = this.ready.filter((item) => item !== task);
        // 原生解码未结束时仍计入活动任务，不能假称已终止。
        if (!this.running.has(task)) this.tasks.delete(task);
        if (this.ready.length === 0 && this.frame !== null) {
          this.cancelFrame(this.frame);
          this.frame = null;
        }
        this.pump();
      },
    };
  }

  private pump() {
    while (this.running.size < 4) {
      const prefetching = [...this.running].filter((task) => task.priority === 'prefetch').length;
      // 前台详情查看器优先于被遮挡在后的网格缩略图进入槽位。
      let index = this.waiting.findIndex((task) => task.urgent && task.priority === 'visible');
      if (index < 0) index = this.waiting.findIndex((task) => task.priority === 'visible');
      if (index < 0 && prefetching < 1 && this.waiting.length > 0) index = 0;
      if (index < 0) return;
      const [task] = this.waiting.splice(index, 1);
      this.running.add(task);
      void Promise.resolve().then(() => {
        if (!task.controller.signal.aborted) return task.run(task.controller.signal);
      }).then(() => this.finish(task, true), cause => this.finish(task, false, cause));
    }
  }

  private finish(task: Task, succeeded: boolean, cause?: unknown) {
    this.running.delete(task);
    if (task.controller.signal.aborted) this.tasks.delete(task);
    else if (succeeded) {
      this.ready.push(task);
      this.scheduleFrame();
    } else {
      this.tasks.delete(task);
      task.failed(cause);
    }
    this.pump();
  }

  private scheduleFrame() {
    if (this.frame !== null || this.ready.length === 0) return;
    this.frame = this.requestFrame(() => {
      this.frame = null;
      // 每帧分批显示，避免热缓存命中后同时提交整个窗口；前台详情项最先发布。
      for (let i = 0; i < 2 && this.ready.length > 0; i++) {
        let next = this.ready.findIndex((task) => task.urgent && task.priority === 'visible');
        if (next < 0) next = this.ready.findIndex((task) => task.priority === 'visible');
        const [task] = this.ready.splice(next >= 0 ? next : 0, 1);
        this.tasks.delete(task);
        if (!task.controller.signal.aborted) task.publish();
      }
      this.scheduleFrame();
    });
  }
}

export const previewQueue = new PreviewQueue();
