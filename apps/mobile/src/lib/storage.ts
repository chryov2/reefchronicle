import AsyncStorage from '@react-native-async-storage/async-storage';
import { MutationQueue, ResponseCache, type KeyValueStorage } from './cache';

const storage: KeyValueStorage = {
	getItem: (k) => AsyncStorage.getItem(k),
	setItem: (k, v) => AsyncStorage.setItem(k, v),
	removeItem: (k) => AsyncStorage.removeItem(k),
	getAllKeys: () => AsyncStorage.getAllKeys()
};

/** App-wide response cache and offline mutation queue. */
export const responseCache = new ResponseCache(storage);
export const mutationQueue = new MutationQueue(storage);
