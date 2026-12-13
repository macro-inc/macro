import { createMemo, Show, splitProps } from 'solid-js';
import { AddColumnButton } from '../components/add-column-button';
import { useDatabase } from '../context/database';
import {
  type EntityPropertyEditing,
  EntityPropertyEditingContext,
  type EntityPropertyHost,
  useEntityPropertyEditing,
} from '../context/entity-property-editing';
import { FormulaEditingContext } from '../context/formula-editing';
import {
  OptionEditingContext,
  useOptionEditing,
} from '../context/option-editing';
import {
  DatabaseRecordsView,
  type DatabaseRecordsViewProps,
} from './database-records-view';

type HostProps = Omit<
  DatabaseRecordsViewProps,
  | 'name'
  | 'source'
  | 'canEdit'
  | 'canAddRows'
  | 'onChangeColumnType'
  | 'onDeleteColumn'
  | 'onReorderColumns'
  | 'onRenameColumn'
  | 'createColumn'
  | 'addColumn'
> & {
  /** Host-supplied feature flag and property catalog reader for entity-property columns. */
  entityPropertyHost?: EntityPropertyHost;
};

/** The complete records editor, wired once to the surrounding database controller. */
export function DatabaseRecords(props: HostProps) {
  const [local, viewProps] = splitProps(props, ['entityPropertyHost']);
  const database = useDatabase();
  const hostOptions = useOptionEditing();
  const hostEntityProperty = useEntityPropertyEditing();
  const entityPropertyEditing = createMemo<EntityPropertyEditing | undefined>(
    () => {
      const inherited = hostEntityProperty();
      if (inherited) return inherited;
      const editing = database.entityPropertyEditing();
      const host = local.entityPropertyHost;
      if (!editing || !host) return undefined;
      return {
        canCreate: host.canCreate,
        columns: editing.columns,
        useDefinitions: host.useDefinitions,
        createEntityPropertyColumn: editing.createEntityPropertyColumn,
        setEntityProperty: editing.setEntityProperty,
      };
    }
  );
  return (
    <OptionEditingContext.Provider
      value={hostOptions ?? database.optionEditing()}
    >
      <FormulaEditingContext.Provider value={database.formulaEditing()}>
        <EntityPropertyEditingContext.Provider value={entityPropertyEditing}>
          <DatabaseRecordsView
            {...viewProps}
            name={database.data.table()?.name ?? ''}
            source={database.data.rows}
            canEdit={database.capabilities().editRows}
            canAddRows={database.capabilities().addRows}
            onChangeColumnType={database.schemaEditing()?.changeType}
            onDeleteColumn={database.schemaEditing()?.remove}
            onReorderColumns={database.schemaEditing()?.reorder}
            onRenameColumn={database.schemaEditing()?.rename}
            createColumn={database.schemaEditing()?.createDefaultColumn}
            addColumn={
              database.schemaEditing()
                ? (label, onCreated, iconOnly) => (
                    <Show when={database.schemaEditing()}>
                      {(schema) => (
                        <AddColumnButton
                          create={schema().createDefaultColumn}
                          label={label}
                          iconOnly={iconOnly}
                          onCreated={onCreated}
                        />
                      )}
                    </Show>
                  )
                : undefined
            }
          />
        </EntityPropertyEditingContext.Provider>
      </FormulaEditingContext.Provider>
    </OptionEditingContext.Provider>
  );
}
