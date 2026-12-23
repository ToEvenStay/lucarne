# Lucarne

Petite app native pour macOS, écrite en Rust, qui montre un aperçu de chaque fenêtre
quand vous survolez une app dans le Dock. Un clic sur un aperçu mène à la fenêtre.

![Trois aperçus de fenêtres au-dessus du Dock](docs/lucarne.png)

**[lucarne.toevenstay.com](https://lucarne.toevenstay.com)** · [English](README.md)

## Installer

macOS 14.4 ou plus récent, Apple Silicon :

```sh
curl -fsSL https://lucarne.toevenstay.com/install.sh | sh
```

Ou téléchargez [Lucarne.dmg](https://github.com/ToEvenStay/lucarne/releases/latest/download/Lucarne.dmg)
et glissez Lucarne dans Applications. L'app n'est pas signée par un compte
développeur Apple payant : macOS bloque la première ouverture d'une copie
téléchargée par le navigateur. Autorisez-la dans Réglages Système, Confidentialité
et sécurité, « Ouvrir quand même ».

Au premier lancement, Lucarne demande deux autorisations :

- **Accessibilité**, pour savoir quelle icône du Dock vous survolez, et pour afficher,
  réduire ou fermer la fenêtre choisie.
- **Enregistrement de l'écran**, pour dessiner les aperçus. Sans elle, vous voyez
  l'icône de l'app et le titre des fenêtres.

Après une mise à jour, macOS peut les redemander : sans certificat payant, il prend
chaque version pour une nouvelle app. Si une autorisation est active mais sans effet,
retirez Lucarne de la liste avec le bouton −, puis autorisez-la de nouveau.

## Ce qu'elle fait

- **Voir** : survolez une icône du Dock pour voir les fenêtres de l'app, y compris
  réduites, en plein écran ou sur un autre bureau.
- **Basculer** : cliquez sur un aperçu. Lucarne change de bureau ou rouvre la fenêtre
  s'il le faut.
- **Ranger** : fermez ou réduisez une fenêtre depuis son aperçu. Un clic du milieu la ferme.
- **Piloter la musique** : précédent, pause et suivant pour Spotify et Musique,
  directement dans l'aperçu. macOS demande votre accord au premier clic sur les commandes.
- **Réglages**, dans l'icône de la barre de menus : taille des aperçus, aperçu pour les
  apps à une seule fenêtre (désactivé au départ), ouverture au démarrage.

Cliquer sur une icône du Dock garde son effet habituel.

Pas de compte, pas de statistiques, aucun accès au réseau. Les aperçus restent en
mémoire et ne sont jamais enregistrés.

## Limites

- macOS n'offre rien de public pour capturer une fenêtre réduite ni pour basculer vers
  une fenêtre d'un autre bureau. Lucarne passe par des fonctions privées du système :
  elle ne peut pas être sur l'App Store, et une mise à jour de macOS peut en casser une partie.
- Une fenêtre d'un autre bureau que Lucarne n'a jamais vue de près peut être ouverte
  depuis son aperçu, mais pas fermée ni réduite.
- Les onglets en arrière-plan n'ont pas leur propre aperçu.

## Compiler

    cargo test
    ./paquet/creer-app.sh            # dist/Lucarne.dmg
    ./paquet/creer-app.sh --local    # dist/Lucarne.app, signée par votre certificat

Il faut [Rust](https://rustup.rs) et les outils en ligne de commande de Xcode. Avec
`--local`, macOS garde les autorisations d'une compilation à l'autre.

`Lucarne.app/Contents/MacOS/lucarne --list` affiche les fenêtres que Lucarne voit,
utile quand il en manque une. Le rôle de chaque fichier est dans le
[README anglais](README.md#build).

## Licence

[MIT](LICENSE)
