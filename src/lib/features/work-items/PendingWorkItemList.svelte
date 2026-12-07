<script lang="ts">
  import type { PendingWorkItemDto } from '../../contracts/workItems';
  import PendingWorkItemRow from './PendingWorkItemRow.svelte';

  interface Props {
    workItems: readonly PendingWorkItemDto[];
    label?: string;
    busy?: boolean;
    onEdit: (workItemId: string) => void;
    /** 待安排视图提供；其他状态不传时不显示「安排日期」。 */
    onPlanDate?: (workItemId: string) => void;
  }

  let { workItems, label = '待安排工作列表', busy = false, onEdit, onPlanDate }: Props = $props();
</script>

<ul class="work-item-list" aria-label={label} data-pending-list>
  {#each workItems as workItem (workItem.id)}
    <li class="work-item-list__item">
      <PendingWorkItemRow {workItem} {busy} {onEdit} {onPlanDate} />
    </li>
  {/each}
</ul>

<style>
  .work-item-list {
    margin: 0;
    padding: 0;
    overflow: hidden;
    border: 1px solid var(--color-divider);
    border-radius: var(--radius-lg);
    background-color: var(--color-surface);
    list-style: none;
  }

  .work-item-list__item + .work-item-list__item {
    border-top: 1px solid var(--color-divider-subtle);
  }
</style>
