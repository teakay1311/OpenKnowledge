<script lang="ts">
  const params = new URLSearchParams(window.location.search);
  const id = params.get('id') ?? 'UI-001';
</script>

<main data-harness-id={id}>Visual Harness: {id}</main>
