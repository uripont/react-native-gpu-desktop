// A long list, and the state libraries that feed one.
import { FlashList } from '@shopify/flash-list';
import { QueryClient, QueryClientProvider, useQuery } from '@tanstack/react-query';
import { useEffect } from 'react';
import { Pressable, StyleSheet, Text, View } from 'react-native';
import { create } from 'zustand';

import { report } from '../Row';

const queries = new QueryClient();
const useStarred = create((set) => ({
  starred: [],
  star: (id) => set(({ starred }) => ({ starred: [...starred, id] })),
}));

async function loadItems() {
  await new Promise((resolve) => setTimeout(resolve, 50));
  return Array.from({ length: 1000 }, (_, id) => ({ id, title: `Item ${id}` }));
}

function Items() {
  const { data } = useQuery({ queryKey: ['items'], queryFn: loadItems });
  const { starred, star } = useStarred();
  useEffect(() => {
    if (data) report(`loaded ${data.length}`);
  }, [data]);
  useEffect(() => {
    if (starred.length > 0) report(`starred ${starred.at(-1)}`);
  }, [starred]);
  return (
    <FlashList
      data={data}
      extraData={starred}
      onEndReached={() => data && report('end of the list')}
      renderItem={({ item }) => (
        <Pressable style={styles.item} onPress={() => star(item.id)}>
          <Text>
            {starred.includes(item.id) ? '★ ' : ''}
            {item.title}
          </Text>
        </Pressable>
      )}
    />
  );
}

export default function Lists() {
  return (
    <QueryClientProvider client={queries}>
      <View style={{ flex: 1 }}>
        <Items />
      </View>
    </QueryClientProvider>
  );
}

const styles = StyleSheet.create({
  item: { height: 50, paddingHorizontal: 20, justifyContent: 'center' },
});
