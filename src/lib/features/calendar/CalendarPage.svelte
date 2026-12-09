<script lang="ts">
  import { onMount } from 'svelte';

  import {
    clearCalendarOverride,
    getCalendarMonth,
    setCalendarOverride,
    ReviewIpcError
  } from '../../bridge/review';
  import type {
    CalendarDayDto,
    CalendarDayType,
    CalendarMonthDto,
    CalendarSource
  } from '../../contracts/review';
  import { formatBusinessDateWithWeekday } from '../../presentation/businessDate';
  import Button from '../../ui/components/Button.svelte';
  import PageHeader from '../../ui/components/PageHeader.svelte';
  import { review } from '../review/review.svelte';

  interface Props {
    onBack: () => void;
  }

  let { onBack }: Props = $props();

  const today = new Date().toLocaleDateString('en-CA', { timeZone: 'Asia/Shanghai' });
  let year = $state(Number(today.slice(0, 4)));
  let month = $state(Number(today.slice(5, 7)));

  let monthData = $state<CalendarMonthDto | null>(null);
  let loading = $state(false);
  let loadError = $state<string | null>(null);

  let selectedDate = $state<string | null>(null);
  let editorDayType = $state<CalendarDayType>('workday');
  let editorNote = $state('');
  let saving = $state(false);
  let editorError = $state<string | null>(null);

  const selectedDay = $derived(
    selectedDate === null
      ? null
      : (monthData?.days.find((day) => day.date === selectedDate) ?? null)
  );
  const monthLabel = $derived(`${year}年${month}月`);
  const leadingBlanks = $derived((new Date(Date.UTC(year, month - 1, 1)).getUTCDay() + 6) % 7);
  const weekdayLabels = ['一', '二', '三', '四', '五', '六', '日'] as const;

  function sourceLabel(source: CalendarSource): string {
    if (source === 'manual') {
      return '手动';
    }
    return source === 'official' ? '官方' : '默认';
  }

  function dayTypeLabel(dayType: CalendarDayType): string {
    return dayType === 'workday' ? '工作日' : '休息日';
  }

  async function load(): Promise<void> {
    loading = true;
    loadError = null;
    try {
      monthData = await getCalendarMonth(year, month);
      if (selectedDate !== null && monthData.days.every((day) => day.date !== selectedDate)) {
        selectedDate = null;
      }
    } catch (cause: unknown) {
      loadError = cause instanceof ReviewIpcError ? `${cause.message}（${cause.code}）` : '读取工作日历失败。';
    } finally {
      loading = false;
    }
  }

  function changeMonth(delta: number): void {
    const next = new Date(Date.UTC(year, month - 1 + delta, 1));
    year = next.getUTCFullYear();
    month = next.getUTCMonth() + 1;
    selectedDate = null;
    editorError = null;
    void load();
  }

  function selectDay(day: CalendarDayDto): void {
    selectedDate = day.date;
    editorDayType = day.dayType;
    editorNote = day.note ?? '';
    editorError = null;
  }

  async function saveOverride(): Promise<void> {
    if (selectedDate === null || saving) {
      return;
    }
    saving = true;
    editorError = null;
    try {
      const updated = await setCalendarOverride(selectedDate, editorDayType, editorNote);
      await load();
      const current = monthData?.days.find((day) => day.date === updated.date);
      if (current !== undefined) {
        selectDay(current);
      }
      void review.refresh();
    } catch (cause: unknown) {
      editorError =
        cause instanceof ReviewIpcError ? `${cause.message}（${cause.code}）` : '保存工作日历失败。';
    } finally {
      saving = false;
    }
  }

  async function restoreDefault(): Promise<void> {
    if (selectedDate === null || saving) {
      return;
    }
    saving = true;
    editorError = null;
    try {
      const updated = await clearCalendarOverride(selectedDate);
      await load();
      const current = monthData?.days.find((day) => day.date === updated.date);
      if (current !== undefined) {
        selectDay(current);
      }
      void review.refresh();
    } catch (cause: unknown) {
      editorError =
        cause instanceof ReviewIpcError ? `${cause.message}（${cause.code}）` : '恢复默认失败。';
    } finally {
      saving = false;
    }
  }

  onMount(() => {
    void load();
  });
</script>

<svelte:head>
  <title>工作日历 · WorkManager</title>
</svelte:head>

<PageHeader
  title="工作日历"
  subtitle="官方节假日与调休、周历默认推断和手动覆盖；手动设置优先级最高。"
>
  {#snippet actions()}
    <Button variant="secondary" actionName="calendar-back" onclick={onBack}>返回设置</Button>
  {/snippet}
</PageHeader>

<section class="calendar-page" data-calendar-page>
  <div class="calendar-toolbar">
    <Button variant="secondary" size="sm" actionName="calendar-prev" onclick={() => changeMonth(-1)}>
      ‹ 上一月
    </Button>
    <h2>{monthLabel}</h2>
    <Button variant="secondary" size="sm" actionName="calendar-next" onclick={() => changeMonth(1)}>
      下一月 ›
    </Button>
  </div>

  {#if loadError !== null}
    <div class="calendar-error" role="alert">
      <span>{loadError}</span>
      <Button variant="secondary" size="sm" onclick={() => void load()}>重新加载</Button>
    </div>
  {/if}

  <div class="calendar-grid" aria-label={monthLabel}>
    {#each weekdayLabels as label (label)}
      <div class="weekday">{label}</div>
    {/each}
    {#each Array(leadingBlanks) as _, index (index)}
      <div class="calendar-blank" aria-hidden="true"></div>
    {/each}
    {#each monthData?.days ?? [] as day (day.date)}
      <button
        type="button"
        class="calendar-day calendar-day--{day.dayType}"
        class:calendar-day--selected={selectedDate === day.date}
        data-calendar-date={day.date}
        data-day-type={day.dayType}
        data-source={day.source}
        aria-label={`${formatBusinessDateWithWeekday(day.date)}，${dayTypeLabel(day.dayType)}，来源${sourceLabel(day.source)}${day.note !== null ? `，${day.note}` : ''}`}
        onclick={() => selectDay(day)}
      >
        <span class="day-number">{Number(day.date.slice(8, 10))}</span>
        <span class="day-type">{dayTypeLabel(day.dayType)}</span>
        <span class="day-source">{sourceLabel(day.source)}</span>
        {#if day.note !== null}
          <span class="day-note" title={day.note}>{day.note}</span>
        {/if}
        {#if day.isToday}
          <span class="day-today">今天</span>
        {/if}
      </button>
    {/each}
  </div>

  {#if loading}
    <p class="calendar-loading" role="status">正在读取工作日历…</p>
  {/if}

  <section class="calendar-legend" aria-label="图例">
    <span><i class="dot dot--workday"></i>工作日</span>
    <span><i class="dot dot--restday"></i>休息日</span>
    <span><i class="dot dot--manual"></i>手动覆盖</span>
    <span class="legend-note">默认推断不冒充官方数据；手动覆盖可覆盖官方与默认。</span>
  </section>

  {#if selectedDay !== null}
    <section class="calendar-editor" aria-labelledby="calendar-editor-title" data-calendar-editor>
      <div class="editor-heading">
        <h2 id="calendar-editor-title">{formatBusinessDateWithWeekday(selectedDay.date)}</h2>
        <span class="editor-current">
          当前：{dayTypeLabel(selectedDay.dayType)} · 来源{sourceLabel(selectedDay.source)}
          {#if selectedDay.note !== null}· {selectedDay.note}{/if}
        </span>
      </div>
      <div class="editor-fields">
        <label class="editor-field">
          <span>日期类型</span>
          <select bind:value={editorDayType} data-field="calendar-day-type">
            <option value="workday">工作日</option>
            <option value="restday">休息日</option>
          </select>
        </label>
        <label class="editor-field editor-field--wide">
          <span>备注（可选，最多 200 字）</span>
          <input
            type="text"
            maxlength="200"
            bind:value={editorNote}
            placeholder="例如：公司临时加班 / 公司休假"
            data-field="calendar-note"
          />
        </label>
      </div>
      {#if editorError !== null}
        <p class="editor-error" role="alert">{editorError}</p>
      {/if}
      <div class="editor-actions">
        <Button actionName="set-override" loading={saving} onclick={() => void saveOverride()}>
          保存手动覆盖
        </Button>
        <Button
          variant="secondary"
          actionName="clear-override"
          disabled={saving || selectedDay.source !== 'manual'}
          onclick={() => void restoreDefault()}
        >
          恢复默认
        </Button>
        <span class="editor-hint">手动覆盖优先于官方节假日与周历默认。</span>
      </div>
    </section>
  {:else if monthData !== null}
    <p class="calendar-hint">选择一天查看来源并设置手动覆盖。</p>
  {/if}
</section>

<style>
  .calendar-page {
    max-width: 920px;
  }

  .calendar-toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    margin-bottom: var(--space-3);
  }

  .calendar-toolbar h2 {
    font-size: var(--font-size-section-title);
    font-weight: 700;
  }

  .calendar-grid {
    display: grid;
    grid-template-columns: repeat(7, minmax(0, 1fr));
    gap: var(--space-1);
  }

  .weekday {
    padding: var(--space-1) 0;
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
    font-weight: 600;
    text-align: center;
  }

  .calendar-blank {
    min-height: 74px;
  }

  .calendar-day {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 1px;
    min-height: 74px;
    padding: var(--space-2);
    border: 1px solid var(--color-divider);
    border-radius: var(--radius-sm);
    background-color: var(--color-surface);
    color: var(--color-text-primary);
    text-align: left;
    cursor: pointer;
  }

  .calendar-day--restday {
    background-color: var(--color-surface-muted);
  }

  .calendar-day:hover {
    border-color: var(--color-accent-soft-border);
  }

  .calendar-day--selected {
    border-color: var(--color-accent);
    box-shadow: 0 0 0 1px var(--color-accent) inset;
  }

  .day-number {
    font-size: var(--font-size-body);
    font-weight: 700;
  }

  .day-type {
    font-size: var(--font-size-caption);
    font-weight: 600;
  }

  .calendar-day--workday .day-type {
    color: var(--color-accent-strong);
  }

  .calendar-day--restday .day-type {
    color: var(--color-text-secondary);
  }

  .day-source,
  .day-note {
    display: block;
    max-width: 100%;
    color: var(--color-text-secondary);
    font-size: 11px;
    line-height: 1.3;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .day-note {
    color: var(--color-warning-text);
  }

  .day-today {
    margin-top: auto;
    padding: 0 6px;
    border-radius: var(--radius-pill);
    background-color: var(--color-accent-soft);
    color: var(--color-accent-strong);
    font-size: 10px;
    font-weight: 700;
  }

  .calendar-loading,
  .calendar-hint {
    margin-top: var(--space-3);
    color: var(--color-text-secondary);
    font-size: var(--font-size-auxiliary);
  }

  .calendar-legend {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-3);
    margin-top: var(--space-3);
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
  }

  .legend-note {
    flex: 1 1 100%;
    color: var(--color-text-secondary);
  }

  .dot {
    display: inline-block;
    width: 8px;
    height: 8px;
    margin-right: 4px;
    border-radius: 50%;
  }

  .dot--workday {
    background-color: var(--color-accent);
  }

  .dot--restday {
    background-color: var(--color-border-strong);
  }

  .dot--manual {
    background-color: var(--color-warning);
  }

  .calendar-editor {
    margin-top: var(--space-5);
    padding: var(--space-4);
    border: 1px solid var(--color-divider);
    border-radius: var(--radius-lg);
    background-color: var(--color-surface);
  }

  .editor-heading {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--space-2);
  }

  .editor-heading h2 {
    font-size: var(--font-size-section-title);
    font-weight: 600;
  }

  .editor-current {
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
  }

  .editor-fields {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-3);
    margin-top: var(--space-3);
  }

  .editor-field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 160px;
  }

  .editor-field--wide {
    flex: 1 1 320px;
  }

  .editor-field span {
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
  }

  .editor-field select,
  .editor-field input {
    padding: 7px 9px;
    border: 1px solid var(--color-border-strong);
    border-radius: var(--radius-sm);
    background-color: var(--color-surface);
    color: var(--color-text-primary);
    font: inherit;
    font-size: var(--font-size-auxiliary);
  }

  .editor-error {
    margin-top: var(--space-2);
    color: var(--color-danger-text);
    font-size: var(--font-size-auxiliary);
  }

  .editor-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    margin-top: var(--space-3);
  }

  .editor-hint {
    color: var(--color-text-secondary);
    font-size: var(--font-size-caption);
  }

  .calendar-error {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    margin-bottom: var(--space-3);
    padding: var(--space-2) var(--space-3);
    border: 1px solid var(--color-danger-border);
    border-radius: var(--radius-sm);
    background-color: var(--color-danger-bg);
    color: var(--color-danger-text);
    font-size: var(--font-size-auxiliary);
  }

  @media (max-width: 860px) {
    .calendar-day {
      min-height: 64px;
      padding: var(--space-1);
    }

    .day-source,
    .day-note {
      display: none;
    }
  }
</style>
