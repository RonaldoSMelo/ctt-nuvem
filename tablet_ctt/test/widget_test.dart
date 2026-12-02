// Smoke test: o painel do tablet monta sem erros.
import 'package:flutter_test/flutter_test.dart';
import 'package:tablet_ctt/main.dart';

void main() {
  testWidgets('painel monta e mostra o titulo', (tester) async {
    await tester.pumpWidget(const TabletApp());
    expect(find.text('Tablet CTT · Concentrador'), findsOneWidget);
  });
}
