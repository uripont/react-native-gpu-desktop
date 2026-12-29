// -------------------------------------------------------------- 5 lists

import React from 'react';
import {FlatList, ScrollView, Text, View} from 'react-native';
import {Section, tokens} from './shared';
import {FLAT_ROW_HEIGHT, styles} from './styles';

const ROWS = Array.from({length: 200}, (_, i) => ({
  id: i,
  name: `Row ${String(i).padStart(3, '0')}`,
  detail: ['queued', 'running', 'done', 'failed'][i % 4],
}));

const CHIPS = Array.from({length: 30}, (_, i) => `chip ${i}`);

type Item = {id: string; label: string};
const FLAT_DATA: Item[] = Array.from({length: 500}, (_, i) => ({
  id: `item-${i}`,
  label: `FlatList item ${i}`,
}));

export function ListsScreen(): React.JSX.Element {
  const renderItem = React.useCallback(
    ({item, index}: {item: Item; index: number}) => (
      <View
        style={[
          styles.flatRow,
          index % 2 === 1 ? {backgroundColor: tokens.stripe} : null,
        ]}>
        <Text style={styles.flatRowText}>{item.label}</Text>
      </View>
    ),
    [],
  );

  return (
    <View style={styles.screen}>
      <Section title="Horizontal ScrollView">
        <ScrollView
          horizontal={true}
          style={styles.chipStrip}
          contentContainerStyle={styles.chipStripContent}>
          {CHIPS.map((chip, i) => (
            <View
              key={chip}
              style={[
                styles.chip,
                i % 3 === 0 ? {borderColor: tokens.accent} : null,
              ]}>
              <Text style={styles.chipText}>{chip}</Text>
            </View>
          ))}
        </ScrollView>
      </Section>

      <Section title="ScrollView, 200 rows, alternating backgrounds">
        <View style={styles.listPanel}>
          <View style={styles.listHeader}>
            <Text style={styles.listHeaderCell}>name</Text>
            <Text style={styles.listHeaderCell}>status</Text>
          </View>
          <ScrollView style={styles.listScroll}>
            {ROWS.map(row => (
              <View
                key={row.id}
                style={[
                  styles.listRow,
                  row.id % 2 === 1 ? {backgroundColor: tokens.stripe} : null,
                ]}>
                <Text style={styles.listCell}>{row.name}</Text>
                <Text
                  style={[
                    styles.listCell,
                    row.detail === 'failed'
                      ? {color: tokens.bad}
                      : row.detail === 'done'
                        ? {color: tokens.good}
                        : null,
                  ]}>
                  {row.detail}
                </Text>
              </View>
            ))}
          </ScrollView>
        </View>
      </Section>

      <Section
        title="FlatList, 500 items"
        hint="keyExtractor + getItemLayout">
        <View style={styles.listPanel}>
          <FlatList
            style={styles.listScroll}
            data={FLAT_DATA}
            renderItem={renderItem}
            keyExtractor={item => item.id}
            getItemLayout={(_data, index) => ({
              length: FLAT_ROW_HEIGHT,
              offset: FLAT_ROW_HEIGHT * index,
              index,
            })}
            initialNumToRender={30}
            windowSize={5}
          />
        </View>
      </Section>
    </View>
  );
}
