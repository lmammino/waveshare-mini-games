"""Italian names of the animals with their articles, for the gen-voices.py of the games."""

FEMININE = {"mucca", "pecora", "papera", "rana", "capra", "scimmia", "mosca", "giraffa"}
NAMES = {
    "cow": "mucca", "horse": "cavallo", "pig": "maiale", "sheep": "pecora", "dog": "cane", "cat": "gatto",
    "duck": "papera", "rooster": "gallo", "frog": "rana", "goat": "capra", "donkey": "asino", "owl": "gufo",
    "mouse": "topolino", "monkey": "scimmia", "chick": "pulcino", "bat": "pipistrello", "fly": "mosca",
    "crab": "granchio", "elephant": "elefante", "giraffe": "giraffa", "kangaroo": "canguro",
    "dolphin": "delfino", "badger": "tasso", "bird": "uccellino", "deer": "cervo", "rabbit": "coniglio",
    "bear": "orso", "lion": "leone", "panda": "panda",
}


def is_feminine(animal):
    return NAMES[animal] in FEMININE


def the(animal):
    """la mucca, il cane, l'orso"""
    name = NAMES[animal]
    if name[0] in "aeiou":
        return f"l'{name}"
    return f"{'la' if is_feminine(animal) else 'il'} {name}"


def a(animal):
    """una mucca, un cane"""
    return f"{'una' if is_feminine(animal) else 'un'} {NAMES[animal]}"


def to_the(animal):
    """alla mucca, al cane, all'orso"""
    name = NAMES[animal]
    if name[0] in "aeiou":
        return f"all'{name}"
    return f"{'alla' if is_feminine(animal) else 'al'} {name}"
