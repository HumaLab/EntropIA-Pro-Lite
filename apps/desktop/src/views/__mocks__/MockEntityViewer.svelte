<script lang="ts">
  let {
    entities = [],
    editingEntityId = null,
    editingValue = '',
    creatableTypes = [],
    newEntityType,
    newEntityValue = '',
    labels,
    onentityclick = () => {},
    onhighlight = () => {},
    onaliasentity = () => {},
    resolveAlias = (value: string) => value,
    oneditvaluechange = () => {},
    onsaveentity = () => {},
    oncancelentityedit = () => {},
    ondeleteentity = () => {},
    onnewentitytypechange = () => {},
    onnewentityvaluechange = () => {},
    oncreateentity = () => false,
  } = $props()

  // El alta real vive detrás del chip +: el mock reproduce ese gesto para que
  // las pruebas de integración recorran el mismo camino que la interfaz.
  let creating = $state(false)
  let typeMenuOpen = $state(false)
</script>

<div data-testid="mock-entity-viewer">
  {#each entities as entity (entity.id)}
    {const canonical = $derived(resolveAlias(entity.value))}
    {#if editingEntityId === entity.id}
      <div data-testid={`mock-entity-editing-${entity.id}`}>
        <input
          type="text"
          aria-label={labels?.editValueAria ?? 'Edit entity value'}
          value={editingValue}
          oninput={(event) => oneditvaluechange(event.currentTarget.value)}
          onkeydown={(event) => {
            if (event.key === 'Enter') onsaveentity(entity.id, event.currentTarget.value)
            if (event.key === 'Escape') oncancelentityedit()
          }}
          onblur={(event) => onsaveentity(entity.id, event.currentTarget.value)}
        />
      </div>
    {:else}
      <button
        type="button"
        data-testid={`mock-entity-${entity.id}`}
        onclick={() => {
          if (entity.startOffset != null && entity.endOffset != null) {
            onhighlight({ startOffset: entity.startOffset, endOffset: entity.endOffset })
          }
          onentityclick(entity)
        }}
      >
        {canonical}
        {#if canonical !== entity.value}
          <span data-testid={`mock-entity-original-${entity.id}`}>{entity.value}</span>
        {/if}
      </button>
      <button
        type="button"
        aria-label={`Same as ${entity.value}`}
        data-testid={`mock-entity-alias-${entity.id}`}
        onclick={() => onaliasentity(entity)}
      >
        same-as
      </button>
      <button
        type="button"
        aria-label={(labels?.deleteEntityAria ?? ((value: string) => `Delete entity ${value}`))(
          entity.value
        )}
        data-testid={`mock-entity-delete-${entity.id}`}
        onclick={() => ondeleteentity(entity.id)}
      >
        delete
      </button>
    {/if}
  {/each}

  {#if creatableTypes.length > 0}
    {#if creating}
      <div data-testid="mock-entity-new">
        <!-- El visor real elige el tipo con su menú temático (nunca un
             select); el mock reproduce ese gesto con elementos simples. -->
        <button
          type="button"
          aria-label={labels?.newEntityTypeAria ?? 'New entity type'}
          aria-haspopup="menu"
          aria-expanded={typeMenuOpen}
          onclick={() => (typeMenuOpen = !typeMenuOpen)}
        >
          {newEntityType ?? creatableTypes[0]}
        </button>
        {#if typeMenuOpen}
          <div role="menu" aria-label={labels?.newEntityTypeAria ?? 'New entity type'}>
            {#each creatableTypes as type (type)}
              <button
                type="button"
                role="menuitemradio"
                aria-checked={(newEntityType ?? creatableTypes[0]) === type}
                onclick={() => {
                  onnewentitytypechange(type)
                  typeMenuOpen = false
                }}
              >
                {type}
              </button>
            {/each}
          </div>
        {/if}
        <input
          type="text"
          aria-label={labels?.newEntityValueAria ?? 'New entity value'}
          value={newEntityValue}
          oninput={(event) => onnewentityvaluechange(event.currentTarget.value)}
        />
        <button
          type="button"
          aria-label={labels?.saveNewEntityAria ?? 'Save the new entity'}
          data-testid="mock-entity-new-save"
          onclick={async () => {
            if (await oncreateentity()) creating = false
          }}
        >
          save
        </button>
      </div>
    {:else}
      <button
        type="button"
        aria-label={labels?.addEntity ?? 'Add entity'}
        data-testid="mock-entity-add"
        onclick={() => {
          creating = true
        }}
      >
        add
      </button>
    {/if}
  {/if}
</div>
