// ---------------------------------------------------- 8 modal + spinner

import React from 'react';
import {ActivityIndicator, Alert, Modal, Text, View} from 'react-native';
import {Button, Section, tokens} from './shared';
import {styles} from './styles';

export function OverlaysScreen(): React.JSX.Element {
  const [modalOpen, setModalOpen] = React.useState(false);
  const [showSpinner, setShowSpinner] = React.useState(true);
  const [answer, setAnswer] = React.useState('none yet');

  return (
    <View style={styles.screen}>
      <Section title="Modal" hint="its own layer above the page, in the same window">
        <View style={styles.rowMiddle}>
          <Button
            label={modalOpen ? 'Close Modal' : 'Open Modal'}
            onPress={() => setModalOpen(open => !open)}
            tone={modalOpen ? 'bad' : 'accent'}
          />
          <Text style={styles.value}>open: {String(modalOpen)}</Text>
        </View>
        {modalOpen ? (
          <Modal
            visible={true}
            transparent={true}
            animationType="none"
            onRequestClose={() => setModalOpen(false)}>
            <View style={styles.modalBackdrop}>
              <View style={styles.modalCard}>
                <Text style={styles.sectionTitle}>Modal content</Text>
                <Text style={styles.body}>
                  A real Modal mounts its own root host view.
                </Text>
                <Button label="Dismiss" onPress={() => setModalOpen(false)} />
              </View>
            </View>
          </Modal>
        ) : null}
      </Section>

      <Section title="Alert" hint="drawn by the app in its own window, not by the system">
        <View style={styles.rowMiddle}>
          <Button
            label="Delete..."
            onPress={() =>
              Alert.alert('Delete the note?', 'It cannot be recovered afterwards.', [
                {text: 'Cancel', style: 'cancel', onPress: () => setAnswer('cancelled')},
                {text: 'Delete', style: 'destructive', onPress: () => setAnswer('deleted')},
              ])
            }
          />
          <Button
            label="Rename..."
            tone="plain"
            onPress={() => Alert.prompt('Rename the note', undefined, text => setAnswer(text), 'plain-text', 'Untitled')}
          />
          <Text style={styles.value}>answer: {answer}</Text>
        </View>
      </Section>

      <Section title="ActivityIndicator">
        <View style={styles.rowMiddle}>
          <Button
            label={showSpinner ? 'Hide spinner' : 'Show spinner'}
            onPress={() => setShowSpinner(v => !v)}
            tone={showSpinner ? 'bad' : 'accent'}
          />
          {showSpinner ? (
            <View style={styles.rowMiddle}>
              <ActivityIndicator size="small" color={tokens.accent} />
              <ActivityIndicator size="large" color={tokens.good} />
            </View>
          ) : (
            <Text style={styles.value}>not mounted</Text>
          )}
        </View>
      </Section>
    </View>
  );
}
